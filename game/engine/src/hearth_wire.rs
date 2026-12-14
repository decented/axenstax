//! Packet 82, `HearthView` (Tier 3 spec §11.3): the private Hearth window, asked for by the player
//! who opens it and sent to nobody else. A joiner sends a [`HearthRequest`] and is answered with
//! [`HearthReply`] packets; a local seat opens the same window with no packet, from the same
//! [`HearthViewBody`] built by `places::standing::view_body`.
//!
//! * [`HearthSlot`] is the authority's per-joiner state: the one open view (its Hearth and the
//!   client-allocated incarnation), the highest `Open` incarnation taken, and what was last sent
//!   and when. It lives beside the joiner's `PlaceSent` and is reset at every site that resets it
//!   (a released slot, a new connection), so a new connection starts again from incarnation 1.
//! * [`HearthClient`] is the joined client's half: the counter that allocates incarnations, the
//!   open view, and the last stage and membership it was told for each Place, with the Place's
//!   incarnation and the `PlaceState` `seq` it was heard under (the line a refused Hearth break
//!   shows is picked from it; `RemoteClient::hearth_known` drops it when the Place is gone or
//!   replaced and lets newer `PlaceState` data win).
//!
//! The wire carries names and bits only: every name is already sanitised and bounded, a body
//! holds no key and no progress value, and the guest list is bounded at 16 (S2 fills it).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::action_wire::BoundedList;
use crate::places::state::PlaceKey;
use crate::quest_wire::Text;

/// At most this many names on the roll in one body, alphabetical, then "and others".
pub const MAX_MEMBERS: usize = 64;
/// At most this many guests in one body.
pub const MAX_GUESTS: usize = 16;
/// A name on the wire: at most this many bytes (and, sanitised, characters).
pub const NAME_LEN: usize = 32;
/// A fresh body is pushed for a change at most this often (ticks), and a `Refresh` is answered
/// at most this often.
pub const BODY_EVERY_TICKS: u64 = 20;
/// A joined client asks for a `Refresh` of an open view this often (ticks).
pub const CLIENT_REFRESH_TICKS: u64 = 200;
/// What the roll says for a member the world has never seen by name (T §7.4).
pub const NAME_UNKNOWN: &str = "a traveller";

/// A name on the wire.
pub type Name = Text<NAME_LEN>;

/// `Material` state codes in [`HearthViewBody::materials`].
pub const STATE_SHORT: u8 = 0;
pub const STATE_TURNING: u8 = 1;
pub const STATE_PLENTIFUL: u8 = 2;

/// Names a present guest (T §11.3). A joiner's is `Joiner { slot, generation }`, the slot's
/// connection generation (`ServerPlayer.attach_gen`), valid while
/// `GameServer::is_joiner_of_gen(slot, generation)` holds; a local seat's is `Seat { seat }`,
/// valid while that seat is present and alive. The two kinds are told apart by the variant,
/// never by a reserved generation number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GuestToken {
    Seat { seat: u8 },
    Joiner { slot: u8, generation: u32 },
}

/// What a request asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HearthOp {
    Open,
    Refresh,
    Close,
    /// v103 (Tier 3 S2) — a member welcomes the present guest `token` names. Carried only by
    /// `ItemAction::Hearth` (a Welcome changes standing, so it is a typed item action, never a
    /// `HearthRequest`: the view's own handler ignores one that arrives there).
    Welcome { token: GuestToken },
}

/// Client to server: open, refresh or close the view of the Hearth at `hearth`, under the
/// client-allocated `incarnation` of that view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HearthRequest {
    pub hearth: [i32; 3],
    pub op: HearthOp,
    pub incarnation: u64,
}

/// The window's content (T §11.3). Built by `places::standing::view_body` for every path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HearthViewBody {
    /// `Stage` as a number: Wild 0 to Town 4.
    pub stage: u8,
    pub alive: bool,
    /// "This place has gone quiet." (T §4.6): Life known, below 450, and once at 450.
    pub quiet_line: bool,
    /// Food, Wood, Stone, Iron, Air: `(state, step)` with the state one of the `STATE_*` codes
    /// and the step from `places::state::step_of` (0 unless Turning).
    pub materials: [(u8, u8); 5],
    /// What the place is short of: ids from T §4.7, 0 for an empty slot.
    pub asks: [u8; 3],
    /// The free material classes (Wood 1, Stone 2, Iron 4).
    pub free: u8,
    /// The roll, alphabetical by the name shown, at most [`MAX_MEMBERS`].
    pub members: BoundedList<Name, MAX_MEMBERS>,
    /// More members than the roll shows: "and others".
    pub more_members: bool,
    /// The present guests (S2 fills it), at most [`MAX_GUESTS`].
    pub guests: BoundedList<(GuestToken, Name), MAX_GUESTS>,
    pub you_are_member: bool,
    pub may_welcome: bool,
    /// v120. What the last recount saw and what the tide still holds back.
    pub stocked: bool,
    pub waiting_for_time: bool,
    /// v121. A neighbouring Aqueduct helps here. No source place or contributor is sent.
    pub irrigated: bool,
}

impl HearthViewBody {
    /// The names on the roll as text (an invalid one reads as unknown).
    pub fn member_names(&self) -> Vec<String> {
        self.members.as_slice().iter().map(|n| n.as_str().map_or_else(|_| NAME_UNKNOWN.to_string(), str::to_string)).collect()
    }

    /// The guests as `(token, name)`.
    pub fn guest_rows(&self) -> Vec<(GuestToken, String)> {
        self.guests
            .as_slice()
            .iter()
            .map(|(t, n)| (*t, n.as_str().map_or_else(|_| NAME_UNKNOWN.to_string(), str::to_string)))
            .collect()
    }

    /// Is every field one this build can show? A body that is not is dropped by the client.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.stage > 4 {
            return Err("a stage past Town");
        }
        if self.materials.iter().any(|&(state, step)| state > STATE_PLENTIFUL || step > 3) {
            return Err("a material state or step out of range");
        }
        let texts_ok = self.members.as_slice().iter().all(|n| n.as_str().is_ok())
            && self.guests.as_slice().iter().all(|(_, n)| n.as_str().is_ok());
        if !texts_ok {
            return Err("a name that is not text");
        }
        Ok(())
    }
}

/// Server to client: the answer to a request, under the incarnation it answers. `view: None`
/// means the view is closed (or was never opened).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HearthReply {
    pub hearth: [i32; 3],
    pub incarnation: u64,
    pub view: Option<HearthViewBody>,
}

// ── The authority's per-joiner state ─────────────────────────────────

#[derive(Debug)]
struct OpenView {
    cell: [i32; 3],
    incarnation: u64,
    sent: Option<HearthViewBody>,
    sent_tick: u64,
    refreshed_tick: Option<u64>,
}

/// What the authority keeps per joiner connection: the one open view and the highest `Open`
/// incarnation taken. Dropped (`Default`) when the slot is released or a new connection takes
/// it, so a new connection starts again from 1.
#[derive(Debug, Default)]
pub struct HearthSlot {
    open: Option<OpenView>,
    highest: u64,
    /// The last few Mirror Welcomes answered, by request number: `(seq, accepted)`. A repeat of one
    /// is answered the same and changes nothing more (T §11.3). A connection's own state, so a new
    /// connection starts empty.
    welcomes: std::collections::VecDeque<(u32, bool)>,
}

/// How many answered Welcomes a slot remembers for a repeat of one.
const WELCOMES_REMEMBERED: usize = 16;

impl HearthSlot {
    /// An `Open` arrives: taken only when its incarnation is above the highest taken, and then
    /// it closes the view that was open (one open view per player). `false`: ignored.
    pub fn take_open(&mut self, incarnation: u64) -> bool {
        if incarnation <= self.highest {
            return false;
        }
        self.highest = incarnation;
        self.open = None;
        true
    }

    /// The `Open` that was taken is answered with a body: the view is now open.
    pub fn begin(&mut self, cell: [i32; 3], incarnation: u64, body: HearthViewBody, tick: u64) {
        self.open = Some(OpenView { cell, incarnation, sent: Some(body), sent_tick: tick, refreshed_tick: None });
    }

    /// The open view's Hearth and incarnation, if one is open.
    pub fn open_view(&self) -> Option<([i32; 3], u64)> {
        self.open.as_ref().map(|o| (o.cell, o.incarnation))
    }

    /// Does a request for `(cell, incarnation)` name the open view? A `Refresh` or `Close` for
    /// any other is ignored (a stale incarnation, or a view already ended).
    pub fn names_open(&self, cell: [i32; 3], incarnation: u64) -> bool {
        self.open.as_ref().is_some_and(|o| o.cell == cell && o.incarnation == incarnation)
    }

    /// A `Refresh` of the open view: answered at most once per [`BODY_EVERY_TICKS`].
    pub fn refresh_due(&mut self, tick: u64) -> bool {
        let Some(o) = &mut self.open else { return false };
        if o.refreshed_tick.is_some_and(|t| tick.saturating_sub(t) < BODY_EVERY_TICKS) {
            return false;
        }
        o.refreshed_tick = Some(tick);
        true
    }

    /// A body went out for the open view.
    pub fn record_sent(&mut self, body: HearthViewBody, tick: u64) {
        if let Some(o) = &mut self.open {
            o.sent = Some(body);
            o.sent_tick = tick;
        }
    }

    /// Is a push of the open view allowed now: at most once per [`BODY_EVERY_TICKS`] since the
    /// last body went out?
    pub fn push_window_open(&self, tick: u64) -> bool {
        self.open.as_ref().is_some_and(|o| tick.saturating_sub(o.sent_tick) >= BODY_EVERY_TICKS)
    }

    /// Is `body` different from what the open view was last sent?
    pub fn changed(&self, body: &HearthViewBody) -> bool {
        self.open.as_ref().is_some_and(|o| o.sent.as_ref() != Some(body))
    }

    /// The view ends (a `Close`, or the server closed it): the highest incarnation taken stays.
    pub fn end(&mut self) {
        self.open = None;
    }

    /// What Mirror answered the Welcome numbered `seq`, if it is one of the last few.
    pub fn welcome_answered(&self, seq: u32) -> Option<bool> {
        self.welcomes.iter().find(|(s, _)| *s == seq).map(|(_, accepted)| *accepted)
    }

    /// Remember that Mirror answered the Welcome numbered `seq` with `accepted`.
    pub fn remember_welcome(&mut self, seq: u32, accepted: bool) {
        if self.welcomes.len() == WELCOMES_REMEMBERED {
            self.welcomes.pop_front();
        }
        self.welcomes.push_back((seq, accepted));
    }
}

// ── The joined client's half ─────────────────────────────────────────

/// What a joined client last learned of one Place from a Hearth view (the line a refused Hearth
/// break shows is picked from it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    pub stage: u8,
    pub you_are_member: bool,
}

/// What the client cached of one Place from a Hearth view: what it learned, the Place's
/// incarnation then and the `PlaceState` `seq` the map held for it then (so a later `PlaceState`
/// is known to be newer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cached {
    pub known: Known,
    pub incarnation: u32,
    pub seq: u32,
}

#[derive(Debug)]
struct ClientOpen {
    cell: [i32; 3],
    incarnation: u64,
    body: Option<HearthViewBody>,
    /// The tick the view was asked for or last answered, for the refresh cadence.
    heard_tick: u64,
}

/// What a received reply did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Received {
    /// Not the open view's (a reply to a view this client closed or replaced, one for another
    /// Hearth, one that does not decode to a showable body): ignored.
    Ignored,
    /// A body, now shown.
    Updated,
    /// The server closed the view.
    Closed,
}

/// The joined client's Hearth window state. Part of the connection: a new connection starts it
/// again, with the counter at 1.
#[derive(Debug)]
pub struct HearthClient {
    next: u64,
    open: Option<ClientOpen>,
    known: BTreeMap<PlaceKey, Cached>,
}

impl Default for HearthClient {
    fn default() -> Self {
        Self { next: 1, open: None, known: BTreeMap::new() }
    }
}

impl HearthClient {
    /// Ask for the view of the Hearth at `cell`: a new incarnation from this connection's own
    /// counter, replacing any view that was open. Returns the request to send.
    pub fn open(&mut self, cell: [i32; 3], tick: u64) -> HearthRequest {
        let incarnation = self.next;
        self.next = self.next.saturating_add(1);
        self.open = Some(ClientOpen { cell, incarnation, body: None, heard_tick: tick });
        HearthRequest { hearth: cell, op: HearthOp::Open, incarnation }
    }

    /// The window closes (Esc, walking off, death, leaving): the `Close` to send, if a view was open.
    pub fn close(&mut self) -> Option<HearthRequest> {
        let o = self.open.take()?;
        Some(HearthRequest { hearth: o.cell, op: HearthOp::Close, incarnation: o.incarnation })
    }

    /// A `Refresh` of the open view, when it has not been heard of for [`CLIENT_REFRESH_TICKS`].
    pub fn refresh_due(&mut self, tick: u64) -> Option<HearthRequest> {
        let o = self.open.as_mut()?;
        if o.body.is_none() || tick.saturating_sub(o.heard_tick) < CLIENT_REFRESH_TICKS {
            return None;
        }
        o.heard_tick = tick;
        Some(HearthRequest { hearth: o.cell, op: HearthOp::Refresh, incarnation: o.incarnation })
    }

    /// Take a reply. Only one for the open view's Hearth and incarnation counts. `place` is the
    /// Place the client's map holds for the Hearth's column right now (key, incarnation and the
    /// `seq` it was heard under), or `None` when the map holds none: what a body says is cached
    /// only for a Place the client knows, under that incarnation.
    pub fn receive(&mut self, reply: HearthReply, tick: u64, place: Option<(PlaceKey, u32, u32)>) -> Received {
        let Some(o) = &mut self.open else { return Received::Ignored };
        if o.cell != reply.hearth || o.incarnation != reply.incarnation {
            return Received::Ignored;
        }
        match reply.view {
            None => {
                self.open = None;
                Received::Closed
            }
            Some(body) if body.validate().is_ok() => {
                if let Some((key, incarnation, seq)) = place {
                    let known = Known { stage: body.stage, you_are_member: body.you_are_member };
                    self.known.insert(key, Cached { known, incarnation, seq });
                }
                o.body = Some(body);
                o.heard_tick = tick;
                Received::Updated
            }
            Some(_) => Received::Ignored,
        }
    }

    /// The Hearth the window is open at, if any (shown or still waiting for its first body).
    pub fn open_cell(&self) -> Option<[i32; 3]> {
        self.open.as_ref().map(|o| o.cell)
    }

    /// The open view's incarnation. Test-only.
    #[cfg(test)]
    pub fn open_incarnation(&self) -> Option<u64> {
        self.open.as_ref().map(|o| o.incarnation)
    }

    /// The body the window shows, once the server has answered.
    pub fn body(&self) -> Option<&HearthViewBody> {
        self.open.as_ref().and_then(|o| o.body.as_ref())
    }

    /// What this client last learned of the Place `key` from a Hearth view, as it was cached.
    pub fn cached(&self, key: PlaceKey) -> Option<Cached> {
        self.known.get(&key).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> HearthViewBody {
        HearthViewBody {
            stage: 1,
            alive: true,
            quiet_line: false,
            materials: [(STATE_PLENTIFUL, 0), (STATE_TURNING, 2), (STATE_SHORT, 0), (STATE_SHORT, 0), (STATE_SHORT, 0)],
            asks: [4, 0, 0],
            free: 0,
            members: BoundedList::new(vec![Name::new("Ada").unwrap()]).unwrap(),
            more_members: false,
            guests: BoundedList::new(vec![]).unwrap(),
            you_are_member: true,
            may_welcome: false,
            stocked: false,
            waiting_for_time: false,
            irrigated: false,
        }
    }

    #[test]
    fn irrigation_appends_one_flag_and_no_source_details() {
        let mut view = body();
        let dry = bincode::serialize(&view).unwrap();
        view.irrigated = true;
        let wet = bincode::serialize(&view).unwrap();
        let (last, prefix) = wet.split_last().unwrap();
        assert_eq!(*last, 1);
        assert_eq!(dry.split_last(), Some((&0, prefix)));
        assert_eq!(bincode::deserialize::<HearthViewBody>(&wet).unwrap(), view);
        assert!(bincode::deserialize::<HearthViewBody>(prefix).is_err());
    }

    #[test]
    fn a_new_open_closes_the_old_view_and_each_open_is_a_new_incarnation() {
        let mut c = HearthClient::default();
        let a = c.open([1, 2, 3], 0);
        let b = c.open([1, 2, 3], 5);
        assert_eq!((a.incarnation, b.incarnation, b.op), (1, 2, HearthOp::Open));
        assert_eq!(c.open_cell(), Some([1, 2, 3]));
        // A reply to the replaced view is dropped; one for the open view is shown.
        let stale = HearthReply { hearth: [1, 2, 3], incarnation: 1, view: Some(body()) };
        assert_eq!(c.receive(stale, 6, None), Received::Ignored);
        assert!(c.body().is_none());
        let ok = HearthReply { hearth: [1, 2, 3], incarnation: 2, view: Some(body()) };
        assert_eq!(c.receive(ok, 7, None), Received::Updated);
        assert!(c.body().is_some());
        // The close carries the open view's own number; the counter moves on, never back.
        assert_eq!(c.close().map(|r| (r.op, r.incarnation)), Some((HearthOp::Close, 2)));
        assert_eq!(c.close(), None, "nothing left to close");
        assert_eq!(c.open([1, 2, 3], 9).incarnation, 3);
    }

    #[test]
    fn a_reply_after_the_view_died_or_for_another_hearth_is_ignored() {
        let mut c = HearthClient::default();
        let reply = |hearth, incarnation| HearthReply { hearth, incarnation, view: Some(body()) };
        assert_eq!(c.receive(reply([0, 0, 0], 1), 0, None), Received::Ignored, "nothing open");
        c.open([0, 0, 0], 0);
        assert_eq!(c.receive(reply([9, 0, 0], 1), 0, None), Received::Ignored, "another Hearth");
        assert_eq!(c.receive(HearthReply { hearth: [0, 0, 0], incarnation: 1, view: None }, 0, None), Received::Closed);
        assert_eq!(c.receive(reply([0, 0, 0], 1), 0, None), Received::Ignored, "after it closed");
    }

    #[test]
    fn a_body_the_client_cannot_show_is_ignored_and_one_it_can_is_remembered_for_its_place() {
        let mut c = HearthClient::default();
        c.open([40, 70, -20], 0);
        let mut bad = body();
        bad.stage = 9;
        let key = PlaceKey::new(2, -2);
        let r = HearthReply { hearth: [40, 70, -20], incarnation: 1, view: Some(bad) };
        assert_eq!(c.receive(r, 1, Some((key, 7, 3))), Received::Ignored);
        assert_eq!(c.cached(key), None);
        let r = HearthReply { hearth: [40, 70, -20], incarnation: 1, view: Some(body()) };
        assert_eq!(c.receive(r.clone(), 1, None), Received::Updated, "shown, but not cached for a Place the map does not hold");
        assert_eq!(c.cached(key), None);
        c.open([40, 70, -20], 2);
        let r = HearthReply { incarnation: 2, ..r };
        assert_eq!(c.receive(r, 3, Some((key, 7, 3))), Received::Updated);
        c.close();
        // Kept under the Place's incarnation and the `PlaceState` seq it was heard under.
        assert_eq!(c.cached(key), Some(Cached { known: Known { stage: 1, you_are_member: true }, incarnation: 7, seq: 3 }));
        assert_eq!(c.cached(PlaceKey::new(25, 0)), None);
    }

    #[test]
    fn the_authority_takes_an_open_only_above_the_highest_and_ignores_a_stale_refresh_or_close() {
        let mut s = HearthSlot::default();
        assert!(s.take_open(1));
        s.begin([1, 2, 3], 1, body(), 0);
        assert!(s.names_open([1, 2, 3], 1));
        assert!(!s.take_open(1), "the same number again");
        assert!(s.take_open(5), "a new Open closes the old view");
        assert_eq!(s.open_view(), None);
        assert!(!s.take_open(3), "below the highest taken");
        s.begin([1, 2, 3], 5, body(), 10);
        assert!(!s.names_open([1, 2, 3], 1), "a Close of an old incarnation names nothing");
        assert!(!s.names_open([9, 2, 3], 5), "nor another Hearth");
        s.end();
        assert!(!s.names_open([1, 2, 3], 5), "ended");
        assert!(!s.take_open(5), "and its number is spent");
    }

    #[test]
    fn a_refresh_and_a_change_are_answered_at_most_once_per_twenty_ticks() {
        let mut s = HearthSlot::default();
        assert!(s.take_open(1));
        s.begin([0, 0, 0], 1, body(), 100);
        assert!(s.refresh_due(105));
        assert!(!s.refresh_due(115));
        assert!(s.refresh_due(125));
        let mut changed = body();
        changed.stage = 2;
        assert!(!s.changed(&body()), "nothing changed");
        assert!(s.changed(&changed));
        assert!(!s.push_window_open(110), "a change inside the 20 ticks waits");
        assert!(s.push_window_open(120));
        s.record_sent(changed.clone(), 120);
        assert!(!s.changed(&changed), "and once sent it is what the view holds");
    }

    #[test]
    fn a_body_is_bounded_on_the_wire() {
        // The list types refuse past their bounds before allocating.
        assert!(BoundedList::<Name, MAX_MEMBERS>::new(vec![Name::new("a").unwrap(); MAX_MEMBERS + 1]).is_err());
        assert!(BoundedList::<(GuestToken, Name), MAX_GUESTS>::new(vec![(GuestToken::Seat { seat: 0 }, Name::new("a").unwrap()); MAX_GUESTS + 1]).is_err());
        assert!(Name::new(&"x".repeat(NAME_LEN + 1)).is_err(), "a name past 32 bytes");
        // A full body (64 names of 32 bytes, 16 guests) is about 3 KiB, as the spec says.
        let long = "n".repeat(NAME_LEN);
        let mut full = body();
        full.members = BoundedList::new(vec![Name::new(&long).unwrap(); MAX_MEMBERS]).unwrap();
        full.guests = BoundedList::new(vec![(GuestToken::Joiner { slot: 3, generation: 7 }, Name::new(&long).unwrap()); MAX_GUESTS]).unwrap();
        let bytes = crate::protocol::serialize_packet(
            crate::protocol::PacketType::HearthView,
            &HearthReply { hearth: [0, 0, 0], incarnation: 1, view: Some(full.clone()) },
        );
        assert!(bytes.len() < 4096, "a full body is a few KiB, not more: {}", bytes.len());
        assert!(bytes.len() > 2048, "and holds all of it: {}", bytes.len());
        let (_, payload) = crate::protocol::deserialize_header(&bytes).unwrap();
        let back: HearthReply = crate::protocol::safe_deserialize(payload).unwrap();
        assert_eq!(back.view, Some(full));
        // A hostile length is refused when decoding: 65 names.
        let mut hostile = Vec::new();
        hostile.extend_from_slice(&[0u8; 12]); // hearth
        hostile.extend_from_slice(&1u64.to_le_bytes()); // incarnation
        hostile.push(1); // Some
        hostile.extend_from_slice(&[1, 1, 0]); // stage, alive, quiet_line
        hostile.extend_from_slice(&[0u8; 10]); // materials
        hostile.extend_from_slice(&[0u8; 3]); // asks
        hostile.push(0); // free
        hostile.extend_from_slice(&((MAX_MEMBERS as u64) + 1).to_le_bytes()); // members: 65
        assert!(crate::protocol::safe_deserialize::<HearthReply>(&hostile).is_err());
    }

    #[test]
    fn a_guest_token_is_two_variants_told_apart_by_the_variant() {
        use std::collections::BTreeSet;
        let seat0 = GuestToken::Seat { seat: 0 };
        let joiner0 = GuestToken::Joiner { slot: 0, generation: 0 };
        let all: BTreeSet<_> = [seat0, joiner0, GuestToken::Joiner { slot: 0, generation: 1 }].into_iter().collect();
        assert_eq!(all.len(), 3, "a seat and a joiner of slot 0 and generation 0 are different tokens");
        let bytes = bincode::serialize(&joiner0).unwrap();
        assert_ne!(bytes, bincode::serialize(&seat0).unwrap());
        assert_eq!(bincode::deserialize::<GuestToken>(&bytes).unwrap(), joiner0);
    }
}
