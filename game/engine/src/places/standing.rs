//! Standing: who is of a place, and the break rule (Tier 3 spec §3.1, §7.1, §7.5).
//!
//! S1 held what the Hearth needs: the standing key of a body, the founder row, the rule for
//! breaking a Hearth and the Hearth window's body. S2 step B4a adds the deeds Built and Tended
//! (T §7.2): the seen set, kept marks, the day mark's count, admission and the 30-day drop. All
//! of the rules below is pure (no `World`): the cell facts the day mark reads come in as a closure.
//! The hooks that read the world (`note_author`, `note_cleared`, `forget_cells`) are in
//! [`super::hooks`] and re-exported here.

use std::collections::BTreeMap;

use crate::authorship::AuthorKey;
use crate::action_wire::BoundedList;
use crate::display_text;
use crate::hearth_wire::{
    GuestToken, HearthViewBody, Name, MAX_GUESTS, MAX_MEMBERS, NAME_LEN, NAME_UNKNOWN, STATE_PLENTIFUL, STATE_SHORT,
    STATE_TURNING,
};

use super::boons::place_boons;
use super::state::{step_of, Cell, Member, Pending, Place, PlaceKey, Rung, RungPhase, Stage};

/// Lived days a member must have been of a place before they may break its Hearth (T §7.5).
pub const NEW_MEMBER_DAYS: u32 = 3;

pub use super::hooks::{
    forget_cells, note_author, note_cleared, note_feast, seen_unkept_by, note_shelf_transfer, shelf_delta, standing_on, welcome, Actor, WelcomeRefused,
};

/// Whose standing is asked about: a local seat, or a joiner and the npub the server verified
/// for it, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body<'a> {
    Seat(u8),
    Joiner { npub: Option<&'a str> },
}

/// The standing key of a body (T §7.1): `AuthorKey::Local(seat)` for every local seat, the
/// verified npub for a joiner, `None` for a joiner with no verified key (it holds no standing
/// anywhere and can found or restore nothing).
pub fn standing_key(body: Body<'_>) -> Option<AuthorKey> {
    match body {
        Body::Seat(seat) => Some(AuthorKey::Local(seat)),
        Body::Joiner { npub } => npub.filter(|n| !n.is_empty()).map(|n| AuthorKey::Npub(n.to_string())),
    }
}

/// Why a Hearth may not be broken (T §3.1, §7.5). One network refusal covers the last three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakRefusal {
    /// A Hamlet or above: "This hearth belongs to the place now."
    Belongs,
    /// A member of fewer than 3 lived days: "Not yet. New people of a place wait three days."
    NotYet,
    /// Anyone else: "Only people of this place can change that."
    Guest,
}

/// Is `key` the founder of `place`?
pub fn is_founder(place: &Place, key: Option<&AuthorKey>) -> bool {
    matches!((&place.founder, key), (Some(f), Some(k)) if f == k)
}

/// Does `key` have a member row in `place` (the founder has one from the day it founded)?
pub fn is_member(place: &Place, key: Option<&AuthorKey>) -> bool {
    key.is_some_and(|k| place.members.contains_key(k))
}

/// Has `key` been a member for at least [`NEW_MEMBER_DAYS`] lived days? Reads the member row's
/// `joined_lived_day` against the world's lived-day counter, and nothing else in the row.
pub fn member_for_three_days(place: &Place, key: Option<&AuthorKey>, lived_day: u32) -> bool {
    key.and_then(|k| place.members.get(k))
        .is_some_and(|m| lived_day.saturating_sub(m.joined_lived_day) >= NEW_MEMBER_DAYS)
}

/// The break rule for the Hearth a standing Place names: only while the place is Wild or Camp,
/// and only by its founder or a member of at least three lived days. Creative bypasses it
/// (the caller's: it never reaches here).
pub fn break_rule(place: &Place, key: Option<&AuthorKey>, lived_day: u32) -> Result<(), BreakRefusal> {
    if place.stage() > Stage::Camp {
        return Err(BreakRefusal::Belongs);
    }
    if is_founder(place, key) || member_for_three_days(place, key, lived_day) {
        return Ok(());
    }
    if is_member(place, key) { Err(BreakRefusal::NotYet) } else { Err(BreakRefusal::Guest) }
}

/// What the Hearth window needs besides the Place (T §11.3): who is looking, how a member is
/// named now, the present guests ([`guests_of`], the one guest rule) and whether standing is on.
pub struct ViewInputs<'a> {
    /// The viewer's standing key: `you_are_member` is whether it has a member row.
    pub viewer: Option<&'a AuthorKey>,
    /// The name the roster shows for a key now (a present player), if any.
    pub current_name: &'a dyn Fn(&AuthorKey) -> Option<String>,
    /// The present, living guests of the place, each with its token and the name shown.
    pub guests: Vec<(GuestToken, String)>,
    /// Is standing on (`hooks::standing_on`: a pace and not Creative)? A member may welcome only then.
    pub standing_on: bool,
    /// The authority counted a live Aqueduct in another place within reach.
    pub irrigated: bool,
}

/// The label a local seat goes by when it has no roster name and more than one seat shares the
/// screen: "Player N", N counting from one (the label the pause menu and the tip jar already use).
/// Split-screen seats have no signed handle, so without it every guest seat would read "a traveller".
pub fn seat_label(seat: u8) -> String {
    format!("Player {}", u16::from(seat) + 1)
}

/// The name standing shows for local seat `seat` of `seats` sharing one screen: its roster name when
/// it has one, else its [`seat_label`] when the screen is shared, else nothing (a lone seat is
/// "friend" in a greeting and "a traveller" in a list, as before). Used wherever standing shows a
/// local seat's name: the guest list, the roll's last name and the villager's greeting.
pub fn local_seat_name(roster: Option<String>, seat: u8, seats: usize) -> String {
    match roster.filter(|n| !n.trim().is_empty()) {
        Some(name) => name,
        None if seats > 1 => seat_label(seat),
        None => String::new(),
    }
}

/// A name as the window shows it: sanitised (`display_text::sanitise`, 32 characters and 32
/// bytes), and [`NAME_UNKNOWN`] when nothing is left.
fn shown_name(raw: &str) -> String {
    let clean = display_text::sanitise(raw, NAME_LEN, NAME_LEN);
    if clean.is_empty() { NAME_UNKNOWN.to_string() } else { clean }
}

fn wire_name(shown: &str) -> Name {
    Name::new(shown).unwrap_or_else(|_| Name::new(NAME_UNKNOWN).expect("the unknown name fits"))
}

/// The Hearth window's body for `place`, the one function every path builds it with: the
/// authority for a joiner (the reply of packet 82) and the client for a local seat (no packet).
/// The roll is each member by their current roster name when present, else by the last name
/// the world saw, else "a traveller" (T §7.4), alphabetical by the name shown and never by
/// seniority, at most 64 with `more_members` set past that.
pub fn view_body(place: &Place, input: &ViewInputs<'_>) -> HearthViewBody {
    let mut roll: Vec<String> = place
        .members
        .iter()
        .map(|(key, row)| shown_name(&(input.current_name)(key).unwrap_or_else(|| row.last_name.clone())))
        .collect();
    roll.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    let more_members = roll.len() > MAX_MEMBERS;
    roll.truncate(MAX_MEMBERS);
    let members = roll.iter().map(|n| wire_name(n)).collect();

    let mut guests: Vec<(GuestToken, String)> =
        input.guests.iter().map(|(t, n)| (*t, shown_name(n))).collect();
    guests.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then_with(|| a.0.cmp(&b.0)));
    guests.truncate(MAX_GUESTS);

    let mut materials = [(STATE_SHORT, 0u8); 5];
    for r in Rung::ALL {
        let rung = &place.rungs[r.index()];
        materials[r.index()] = match rung.phase() {
            RungPhase::Scarce => (STATE_SHORT, 0),
            RungPhase::Turning => (STATE_TURNING, step_of(rung)),
            RungPhase::Plentiful => (STATE_PLENTIFUL, 0),
        };
    }
    let you_are_member = is_member(place, input.viewer);
    let guest_rows: Vec<(GuestToken, Name)> = guests.iter().map(|(t, n)| (*t, wire_name(n))).collect();
    let may_welcome = input.standing_on && you_are_member && !guest_rows.is_empty();
    HearthViewBody {
        stage: place.stage() as u8,
        alive: place.alive(),
        quiet_line: place.life_known && !place.alive() && place.was_alive,
        materials,
        asks: place.asks,
        free: super::boons::announced_free(place_boons(place).free),
        members: BoundedList::new(members).expect("at most 64 names"),
        more_members,
        guests: BoundedList::new(guest_rows).expect("at most 16 guests"),
        you_are_member,
        may_welcome,
        stocked: input.standing_on && place.stocked,
        waiting_for_time: input.standing_on && place.waiting_for_time,
        irrigated: input.standing_on && input.irrigated,
    }
}

// ── Guests and Welcome (T §7.3, §11.3) ──────────────────────────────────────────────────────

/// A body that might be a guest of a place: the one shape every authority lists its bodies in
/// (`HostedServer` its players, a standalone `GameState` its seats), fed to [`guests_of`].
#[derive(Clone, Debug)]
pub struct Candidate {
    /// The body's standing key; `None` (a joiner with no verified key) is never a guest.
    pub key: Option<AuthorKey>,
    /// The token that names this body now: a seat, or a joiner's slot and connection generation.
    pub token: GuestToken,
    /// The roster name the body shows ("" when it has none).
    pub name: String,
    pub pos: glam::Vec3,
    /// In the world and not dead.
    pub alive: bool,
}

/// One present guest of a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guest {
    pub token: GuestToken,
    pub key: AuthorKey,
    /// The name as the window shows it (sanitised; "a traveller" when nothing is left).
    pub name: String,
    /// The sanitised roster name a pending row keeps (empty when the body has none).
    pub roster_name: String,
}

/// The one guest rule (T §11.3): the present, living bodies standing in the footprint of `place`
/// that have a standing key, are not members (the founder has a member row) and are not already
/// welcomed here, at most [`MAX_GUESTS`], sorted as [`view_body`] sorts (lower-cased name, then token). The Hearth window's list and the Welcome's token check both come from
/// here, so every guest listed has a working button and a token that is not in this list is not
/// a guest.
pub fn guests_of(place: &Place, candidates: &[Candidate]) -> Vec<Guest> {
    if place.removed() {
        return Vec::new();
    }
    let mut guests: Vec<Guest> = candidates
        .iter()
        .filter(|c| c.alive)
        .filter(|c| {
            let (cx, cz) = (PlaceKey::column_of(c.pos.x.floor() as i32), PlaceKey::column_of(c.pos.z.floor() as i32));
            place.key.contains_column(cx, cz)
        })
        .filter_map(|c| {
            let key = c.key.as_ref()?;
            let welcomed = place.pending.get(key).is_some_and(|row| row.welcomed);
            (!is_member(place, Some(key)) && !welcomed)
                .then(|| Guest { token: c.token, key: key.clone(), name: shown_name(&c.name), roster_name: clean_name(&c.name) })
        })
        .collect();
    guests.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.token.cmp(&b.token)));
    guests.truncate(MAX_GUESTS);
    guests
}

/// The pure half of a welcome (T §7.3): `welcomed` is set on the guest's pending row. With no row
/// one is made: nothing earned, `gave_net` 0, `gave_day` `today`, `last_deed_lived_day`
/// `lived_day` (the 30-day drop counts from the day it was made, as for a row a transfer makes)
/// and `last_name` the guest's sanitised roster name. An existing row keeps its timestamps. A
/// welcome never admits by itself: admission is the day mark's (`deeds_needed`).
pub fn welcome_row(place: &mut Place, key: &AuthorKey, name: &str, today: u32, lived_day: u32) {
    let row = place.pending.entry(key.clone()).or_insert_with(|| Pending {
        gave_day: today,
        last_deed_lived_day: lived_day,
        last_name: clean_name(name),
        ..Pending::default()
    });
    row.welcomed = true;
}

// ── Deeds: Built and Tended (T §7.2) ────────────────────────────────────────────────────────

/// `Pending.earned` bits, in the order of the spec's table.
pub const DEED_BUILT: u8 = 1;
pub const DEED_TENDED: u8 = 2;
pub const DEED_GAVE: u8 = 4;
pub const DEED_FEASTED: u8 = 8;
pub const DEED_LENT_A_HAND: u8 = 16;
/// Every deed bit; a hand-edited save's other bits count for nothing.
pub const DEED_MASK: u8 = 31;
/// Blocks a guest must have standing at a day mark for Built.
pub const BUILT_NEEDED: usize = 16;
/// Crops or saplings a guest must have standing at a day mark for Tended.
pub const TENDED_NEEDED: usize = 8;
/// The most cells a seen set holds for Built.
pub const BUILT_SEEN_CAP: usize = 32;
/// The most cells a seen set holds for Tended.
pub const TENDED_SEEN_CAP: usize = 16;
/// A pending row with no new deed for this many lived days is dropped.
pub const PENDING_DROP_DAYS: u32 = 30;
/// Different deed kinds a guest needs to become of a place, by default (T §7.2).
pub const DEFAULT_STANDING_DEEDS: u8 = 2;

/// The two deeds that count standing cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeedKind {
    Built,
    Tended,
}

impl DeedKind {
    pub const fn bit(self) -> u8 {
        match self {
            Self::Built => DEED_BUILT,
            Self::Tended => DEED_TENDED,
        }
    }
    pub const fn cap(self) -> usize {
        match self {
            Self::Built => BUILT_SEEN_CAP,
            Self::Tended => TENDED_SEEN_CAP,
        }
    }
    pub const fn needed(self) -> usize {
        match self {
            Self::Built => BUILT_NEEDED,
            Self::Tended => TENDED_NEEDED,
        }
    }
}

/// What the day mark reads of one cell (the world's answer, put into plain values): the recorded
/// author of the block there (`World::author_at`, so `None` when the placed bit is gone or the cell
/// is air), and which deed the block counts for, if any: a paid, player-placed block that is no
/// crop or sapling counts for Built, a crop or sapling for Tended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellFacts {
    pub author: Option<AuthorKey>,
    pub kind: Option<DeedKind>,
}

impl CellFacts {
    /// The day mark's test: the block is of the kind seen and its recorded author is `key`.
    pub fn qualifies(&self, key: &AuthorKey, kind: DeedKind) -> bool {
        self.kind == Some(kind) && self.author.as_ref() == Some(key)
    }
}

/// One pending row's seen set (T §7.2): the cells where an accepted placement or planting by that
/// player was seen, since the world was last loaded, and whether each is marked kept. Runtime
/// only: never saved, digested or handed over, so it is empty after every load, and for that
/// reason it is no part of a row's identity (`PartialEq` is always true).
#[derive(Clone, Debug, Default)]
pub struct Seen {
    built: BTreeMap<Cell, bool>,
    tended: BTreeMap<Cell, bool>,
}

impl PartialEq for Seen {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for Seen {}

impl Seen {
    fn set(&self, kind: DeedKind) -> &BTreeMap<Cell, bool> {
        match kind {
            DeedKind::Built => &self.built,
            DeedKind::Tended => &self.tended,
        }
    }
    fn set_mut(&mut self, kind: DeedKind) -> &mut BTreeMap<Cell, bool> {
        match kind {
            DeedKind::Built => &mut self.built,
            DeedKind::Tended => &mut self.tended,
        }
    }
    pub fn len(&self, kind: DeedKind) -> usize {
        self.set(kind).len()
    }
    pub fn is_empty(&self) -> bool {
        self.built.is_empty() && self.tended.is_empty()
    }
    /// The kind whose set holds `cell`, if either does.
    pub fn kind_of(&self, cell: Cell) -> Option<DeedKind> {
        if self.built.contains_key(&cell) {
            Some(DeedKind::Built)
        } else if self.tended.contains_key(&cell) {
            Some(DeedKind::Tended)
        } else {
            None
        }
    }
    pub fn contains(&self, kind: DeedKind, cell: Cell) -> bool {
        self.set(kind).contains_key(&cell)
    }
    pub fn is_kept(&self, kind: DeedKind, cell: Cell) -> bool {
        self.set(kind).get(&cell).copied().unwrap_or(false)
    }
    /// Take `cell` out of both sets.
    pub fn remove(&mut self, cell: Cell) {
        self.built.remove(&cell);
        self.tended.remove(&cell);
    }
    /// Take `cell` out of whichever set holds it as an unkept entry, and leave a kept mark alone: a
    /// kept mark is credit already given, and nothing a movement, a stamp or a command does to the
    /// cell afterwards undoes it (T §7.2, J13).
    pub fn forget(&mut self, cell: Cell) {
        if self.built.get(&cell) == Some(&false) {
            self.built.remove(&cell);
        }
        if self.tended.get(&cell) == Some(&false) {
            self.tended.remove(&cell);
        }
    }
    /// Mark `cell` kept in the set that holds it.
    pub fn mark_kept(&mut self, cell: Cell) {
        if let Some(k) = self.built.get_mut(&cell) {
            *k = true;
        }
        if let Some(k) = self.tended.get_mut(&cell) {
            *k = true;
        }
    }
    /// Add `cell` to the set for `kind`, as `note_author` does (T §7.2). A cell already there is
    /// the same cell seen again: it stays, and a kept mark is cleared (the guest's block is what
    /// counts now). A full set first drops every cell that no longer qualifies (`qualifies`:
    /// `Some(false)` drops, `Some(true)` and `None` for a cell nobody can read stay; a kept cell
    /// always stays) and then takes the new cell if there is room, and otherwise leaves it out: the
    /// set already holds more than the threshold. Returns whether the cell is in the set.
    pub fn insert(&mut self, kind: DeedKind, cell: Cell, qualifies: &dyn Fn(Cell) -> Option<bool>) -> bool {
        let cap = kind.cap();
        match kind {
            DeedKind::Built => self.tended.remove(&cell),
            DeedKind::Tended => self.built.remove(&cell),
        };
        let set = self.set_mut(kind);
        if let Some(k) = set.get_mut(&cell) {
            *k = false;
            return true;
        }
        if set.len() >= cap {
            set.retain(|c, kept| *kept || qualifies(*c) != Some(false));
        }
        if set.len() >= cap {
            return false;
        }
        set.insert(cell, false);
        true
    }
    /// The cells of one set, in cell order, with their kept marks.
    fn cells(&self, kind: DeedKind) -> Vec<(Cell, bool)> {
        self.set(kind).iter().map(|(c, k)| (*c, *k)).collect()
    }
    fn clear(&mut self, kind: DeedKind) {
        self.set_mut(kind).clear();
    }
}

/// The deeds a guest needs to become of a place (T §7.2): `standing_deeds`, one fewer for a
/// welcomed guest, and never fewer than one.
pub const fn deeds_needed(standing_deeds: u8, welcomed: bool) -> u32 {
    let n = standing_deeds.saturating_sub(welcomed as u8) as u32;
    if n == 0 { 1 } else { n }
}

/// A name as a row keeps it: sanitised to the wire's limits (empty if nothing is left).
pub fn clean_name(raw: &str) -> String {
    display_text::sanitise(raw, NAME_LEN, NAME_LEN)
}

/// The accepted placement or planting of a block the guest `key` is recorded as the author of,
/// at `cell` in `place` (T §7.2, `note_author`): makes the guest's pending row if it has none (no
/// deed earned, `last_deed_lived_day` today, the name as sanitised), writes the name only into a
/// row it makes, and adds the cell to the seen set of `kind`. The caller has asked that the
/// placement is paid, in Survival and in a standing Place; a founder, a member or a Removed Place
/// is no business of a row. A set of a kind already earned takes nothing more.
/// `qualifies` is the day mark's test for a cell already in the set (see [`Seen::insert`]).
pub fn note_placed(
    place: &mut Place,
    key: &AuthorKey,
    name: &str,
    kind: DeedKind,
    cell: Cell,
    lived_day: u32,
    qualifies: &dyn Fn(Cell) -> Option<bool>,
) {
    if place.removed() || is_founder(place, Some(key)) || is_member(place, Some(key)) {
        return;
    }
    let row = place.pending.entry(key.clone()).or_insert_with(|| Pending {
        last_deed_lived_day: lived_day,
        last_name: clean_name(name),
        ..Pending::default()
    });
    if row.earned & kind.bit() == 0 {
        row.seen.insert(kind, cell, qualifies);
    }
}

/// An accepted hand edit by `by` is about to change `cell` (T §7.2, the pure half of `note_cleared`). `facts` is the
/// cell as it stands now. In `by`'s own seen set an unkept entry is taken out (the guest's own edit ends
/// its eligibility), and a kept mark stays (only the guest's own paid placement into the cell clears
/// it, through `Seen::insert`). In another player's set where the cell still qualifies it is marked kept, to
/// count once at the next day mark; where it does not qualify it stays as it is and fails the day
/// mark's test. Returns whether any row marked it kept.
pub fn cell_cleared(place: &mut Place, cell: Cell, by: &AuthorKey, facts: Option<&CellFacts>) -> bool {
    let mut kept = false;
    for (key, row) in place.pending.iter_mut() {
        let Some(kind) = row.seen.kind_of(cell) else { continue };
        if key == by {
            // The guest's own break, bucket or use ends only an unkept entry; a kept mark is credit
            // already given and only the guest's own paid placement into the cell clears it
            // (`Seen::insert`).
            row.seen.forget(cell);
        } else if facts.is_some_and(|f| f.qualifies(key, kind)) {
            row.seen.mark_kept(cell);
            kept = true;
        }
    }
    kept
}

/// Movement, a stamp, an operator command, a blast with no person of the place behind it: `cell`
/// leaves every seen set of the place as an unkept entry, with no kept credit (T §7.2). A kept
/// mark already made stays: it counts once at the next day mark whatever happens to the cell in
/// between, since people of the place cannot undo a guest's deed.
pub fn forget_cell(place: &mut Place, cell: Cell) {
    for row in place.pending.values_mut() {
        row.seen.forget(cell);
    }
}

/// Write the roster name a body in the place shows now into its member row or pending row, only
/// when it changed and never blanking a name (T §7.2). Returns whether a row changed.
pub fn refresh_name(place: &mut Place, key: &AuthorKey, name: &str) -> bool {
    let clean = clean_name(name);
    if clean.is_empty() {
        return false;
    }
    let mut changed = false;
    if let Some(m) = place.members.get_mut(key)
        && m.last_name != clean
    {
        m.last_name = clean.clone();
        changed = true;
    }
    if let Some(p) = place.pending.get_mut(key)
        && p.last_name != clean
    {
        p.last_name = clean;
        changed = true;
    }
    changed
}

/// Items a guest's gift to the Commons Shelves of a place must reach in one day, net of what they
/// took out of them that day, for Gave (T §7.2).
pub const GAVE_NEEDED: i32 = 4;

/// Close the older Gave day of one row (T §7.2, step 1 of the Shelf hook and step one of the day
/// mark): if `gave_day` is not `day` and `gave_net` reached [`GAVE_NEEDED`], the Gave deed is
/// recorded for that closed day (and `last_deed_lived_day` set, unless the kind was already
/// earned: a kind counts once and a repeat extends nothing); then `gave_day` becomes `day` and
/// `gave_net` 0. A row already on `day` is left alone.
fn close_gave_day(row: &mut Pending, day: u32, lived_day: u32) {
    if row.gave_day == day {
        return;
    }
    if row.gave_net >= GAVE_NEEDED && row.earned & DEED_GAVE == 0 {
        row.earned |= DEED_GAVE;
        row.last_deed_lived_day = lived_day;
    }
    row.gave_day = day;
    row.gave_net = 0;
}

/// The pending row of `key` in `place`, made if it has none (no deed earned, `last_deed_lived_day`
/// today, the name as sanitised), for a guest only: a founder, a member and a Removed Place have no
/// business of a row. `None` for any of those.
fn guest_row<'a>(place: &'a mut Place, key: &AuthorKey, name: &str, lived_day: u32) -> Option<&'a mut Pending> {
    if place.removed() || is_founder(place, Some(key)) || is_member(place, Some(key)) {
        return None;
    }
    Some(place.pending.entry(key.clone()).or_insert_with(|| Pending {
        last_deed_lived_day: lived_day,
        last_name: clean_name(name),
        ..Pending::default()
    }))
}

/// A committed Shelf transfer by the guest `key` in `place` (T §7.2, the pure half of
/// `note_shelf_transfer`): makes the guest's row if it has none (withdrawals too, so that taking
/// out and putting back the same items earns nothing), closes an older day first, then applies
/// `delta`, the items that really moved (plus into a Shelf, minus out of one), by `saturating_add`.
/// A transfer that moved nothing counts nothing and makes no row. `today` is the day of the
/// server's `tick_counter` (`shelf::day_of_tick`).
pub fn note_gave(place: &mut Place, key: &AuthorKey, name: &str, today: u32, lived_day: u32, delta: i32) {
    if delta == 0 {
        return;
    }
    let Some(row) = guest_row(place, key, name, lived_day) else { return };
    close_gave_day(row, today, lived_day);
    row.gave_net = row.gave_net.saturating_add(delta);
}

/// A Feast was held with `key` as its holder or as a guest who received a share (T §7.2): the
/// Feasted kind is recorded on the guest's row at once (made if absent; `last_deed_lived_day` set
/// when the kind is new). A kind counts once per guest: a second Feast changes nothing.
/// Admission waits for the day mark.
pub fn note_feasted(place: &mut Place, key: &AuthorKey, name: &str, lived_day: u32) {
    let Some(row) = guest_row(place, key, name, lived_day) else { return };
    if row.earned & DEED_FEASTED == 0 {
        row.earned |= DEED_FEASTED;
        row.last_deed_lived_day = lived_day;
    }
}

/// Tier 3 S9-4 — a Great Work recorded a deed for the guest `key` (Spec W §3.6, T §7.2 "Lent a hand"): the
/// Lent-a-hand kind is recorded on the guest's row at once, as [`note_feasted`] records Feasted (made if absent;
/// `last_deed_lived_day` set when the kind is new). A kind counts once per guest; a member or the founder has no
/// guest row and is untouched. Admission waits for the day mark.
pub fn note_lent_a_hand(place: &mut Place, key: &AuthorKey, name: &str, lived_day: u32) {
    let Some(row) = guest_row(place, key, name, lived_day) else { return };
    if row.earned & DEED_LENT_A_HAND == 0 {
        row.earned |= DEED_LENT_A_HAND;
        row.last_deed_lived_day = lived_day;
    }
}

/// Step one of the day mark (T §7.2): close every row's older Gave day, so a day's gift is
/// judged for its own day and never merged with another's, whatever the place did in between.
fn close_older_gave_days(place: &mut Place, day: u32, lived_day: u32) {
    for row in place.pending.values_mut() {
        close_gave_day(row, day, lived_day);
    }
}

/// Step two: count one row's Built and Tended from its seen set. A kept cell counts once, whatever
/// it holds, and is dropped; any other counts while it qualifies and is dropped when it fails; a
/// cell nobody can read (its column is not held) is left alone, counting nothing. A kind reaching
/// its threshold is earned (and its set is then of no more use).
fn count_row(row: &mut Pending, key: &AuthorKey, lived_day: u32, facts: &dyn Fn(Cell) -> Option<CellFacts>) {
    for kind in [DeedKind::Built, DeedKind::Tended] {
        if row.earned & kind.bit() != 0 {
            row.seen.clear(kind);
            continue;
        }
        let mut n = 0usize;
        for (cell, kept) in row.seen.cells(kind) {
            if kept {
                n += 1;
                row.seen.set_mut(kind).remove(&cell);
                continue;
            }
            match facts(cell) {
                None => {}
                Some(f) if f.qualifies(key, kind) => n += 1,
                Some(_) => {
                    row.seen.set_mut(kind).remove(&cell);
                }
            }
        }
        if n >= kind.needed() {
            row.earned |= kind.bit();
            row.last_deed_lived_day = lived_day;
            row.seen.clear(kind);
        }
    }
}

/// The deed checks of a Place's day mark (T §7.2), in the spec's order: close older Gave days,
/// count Built and Tended from the seen sets, admit every row that has reached standing (in key
/// order; its `last_name` goes into the member row), then drop every row with no new deed for
/// [`PENDING_DROP_DAYS`] lived days. `facts` reads a cell of the world (`None`: not held).
pub fn day_mark_deeds(
    place: &mut Place,
    day: u32,
    lived_day: u32,
    standing_deeds: u8,
    facts: &dyn Fn(Cell) -> Option<CellFacts>,
) {
    close_older_gave_days(place, day, lived_day);
    if place.pending.is_empty() {
        return;
    }
    let keys: Vec<AuthorKey> = place.pending.keys().cloned().collect();
    for key in &keys {
        if let Some(row) = place.pending.get_mut(key) {
            count_row(row, key, lived_day, facts);
        }
    }
    for key in keys {
        let Some(row) = place.pending.get(&key) else { continue };
        let kinds = (row.earned & DEED_MASK).count_ones();
        if kinds < deeds_needed(standing_deeds, row.welcomed) {
            continue;
        }
        let Some(row) = place.pending.remove(&key) else { continue };
        if !place.members.contains_key(&key) {
            let member = Member { joined_seq: place.next_seq, joined_lived_day: lived_day, last_name: row.last_name };
            place.next_seq = place.next_seq.saturating_add(1);
            place.members.insert(key, member);
        }
    }
    place.pending.retain(|_, row| lived_day.saturating_sub(row.last_deed_lived_day) < PENDING_DROP_DAYS);
}
