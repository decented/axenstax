//! S10a G3b-1 tests: the household's say over chat, the receive filter, the shared screen, and the
//! limits stored and shown. Real household files on a temporary profile (the G1 rig), records
//! signed with local `Keys`. The host seat's re-resolve and the operator's tightening are tested on
//! the real hosted server (`hosted_server.rs`'s tests).

use nostr::{Keys, PublicKey};

use super::*;
use crate::admin::test_rig::{now, Rig};
use crate::admin::Body;
use crate::capability::{Capability, GrantScope, Limit, SeatLimits};
use crate::chat_ui::ChatState;
use crate::comms::{speak_ok, CommsLevel, Tier};
use crate::join_rules::tests::friend;
use crate::protocol::ChatWireKind;

/// A machine with an admin, and a child the admin has said may play here.
struct House {
    rig: Rig,
    admin: Keys,
    child: PublicKey,
}

fn administered(name: &str) -> House {
    let mut rig = Rig::new(name);
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let child = Keys::generate().public_key();
    rig.add(&admin, Body::Approve { subject: child, contact: None }).unwrap();
    House { rig, admin, child }
}

impl House {
    fn limit(&mut self, subject: Option<PublicKey>, limits: &[Limit]) {
        let off = limits.iter().copied().collect();
        self.rig.add(&self.admin, Body::Limits { subject, off, guests: None }).unwrap();
    }
    fn level(&mut self, who: &PublicKey, file: Option<CommsLevel>) -> CommsLevel {
        own_seat_level(self.rig.store.household(), who, file, now())
    }
    fn hearing(&mut self, screen: Screen, book: Vec<crate::contacts::Contact>) -> Hearing {
        Hearing::of(self.rig.store.household(), &screen, book, None, now())
    }
}

fn one(pk: PublicKey) -> Screen {
    Screen { owner: Some(pk), seats: 1 }
}

/// A delivered line as a host would send it.
fn delivery(kind: ChatWireKind, from: Option<[u8; 32]>, name: &str, text: &str, room_shared: bool) -> crate::protocol::ChatDeliverPacket {
    crate::protocol::ChatDeliverPacket {
        from_pubkey: from,
        from_name: name.to_string(),
        text: text.to_string(),
        kind,
        room_shared,
        from_copied: false,
    }
}

/// A `System` line with `text`, as the host sends one.
fn system(text: &str) -> crate::protocol::ChatDeliverPacket {
    delivery(ChatWireKind::System, None, "System", text, false)
}

fn line(kind: ChatLineKind, text: &str) -> ChatLine {
    ChatLine { text: text.to_string(), kind, at_tick: 0, copied: false }
}

#[test]
fn chat_with_strangers_is_off_until_its_own_line_is_on() {
    let mut h = administered("g3b-strangers");
    let child = h.child;
    let stranger = Keys::generate().public_key().to_bytes();

    let level = h.level(&child, None);
    assert_eq!(level, CommsLevel::Approved, "no line: contacts only");
    assert!(!speak_ok(level, Tier::Stranger));
    assert!(!h.hearing(one(child), Vec::new()).keeps(ChatWireKind::Player, Some(stranger)));

    // Its own line, granted to this child alone.
    h.rig.grant(&h.admin, Some(child), Capability::ChatAnyone, GrantScope::Standing).unwrap();
    let level = h.level(&child, None);
    assert_eq!(level, CommsLevel::Anyone, "the line is on");
    assert!(speak_ok(level, Tier::Stranger));
    assert!(h.hearing(one(child), Vec::new()).keeps(ChatWireKind::Player, Some(stranger)));

    // Nobody else gains it.
    let sibling = Keys::generate().public_key();
    h.rig.add(&h.admin, Body::Approve { subject: sibling, contact: None }).unwrap();
    assert_eq!(h.level(&sibling, None), CommsLevel::Approved);

    // A machine with no admin has no line to turn on.
    let mut open = Rig::new("g3b-strangers-open");
    let player = Keys::generate().public_key();
    assert_eq!(own_seat_level(open.store.household(), &player, None, now()), CommsLevel::Approved);
}

#[test]
fn no_chat_anyone_line_or_request_exists_yet() {
    let mut h = administered("g3b-no-line");
    let hh = h.rig.store.household();
    assert!(!capability::offers_step_up(hh, Capability::ChatAnyone), "no Ask beside chat with strangers");
    assert!(capability::offers_step_up(hh, Capability::LanPlay), "control: other lines are offered");
    // A remote seat is the host's to cap, at Approved, whatever a joiner's own machine grants.
    h.rig.grant(&h.admin, Some(h.child), Capability::ChatAnyone, GrantScope::Standing).unwrap();
    assert_ne!(crate::charter::comms_level(&h.child.to_bytes()), CommsLevel::Anyone);
}

#[test]
fn the_policy_file_only_tightens_the_household_level() {
    let mut h = administered("g3b-file");
    let child = h.child;
    assert_eq!(h.level(&child, Some(CommsLevel::Anyone)), CommsLevel::Approved, "a file cannot raise");
    assert_eq!(h.level(&child, Some(CommsLevel::Approved)), CommsLevel::Approved);
    assert_eq!(h.level(&child, Some(CommsLevel::Blocked)), CommsLevel::Blocked, "a file lowers");
    h.rig.grant(&h.admin, Some(child), Capability::ChatAnyone, GrantScope::Standing).unwrap();
    assert_eq!(h.level(&child, None), CommsLevel::Anyone);
    assert_eq!(h.level(&child, Some(CommsLevel::Approved)), CommsLevel::Approved, "the tighter wins");
    assert_eq!(h.level(&child, Some(CommsLevel::Blocked)), CommsLevel::Blocked);
}

#[test]
fn the_typed_chat_limit_holds_at_the_seat_and_the_screen() {
    let mut h = administered("g3b-typed");
    let child = h.child;
    let kin = Keys::generate().public_key();
    h.rig.add(&h.admin, Body::Approve { subject: child, contact: Some(kin) }).unwrap();
    let book = vec![friend(kin.to_bytes(), Tier::Kin)];
    assert!(h.hearing(one(child), book.clone()).keeps(ChatWireKind::Player, Some(kin.to_bytes())));
    h.rig.grant(&h.admin, Some(child), Capability::ChatAnyone, GrantScope::Standing).unwrap();

    h.limit(Some(child), &[Limit::TypedChat]);
    assert_eq!(h.level(&child, None), CommsLevel::Blocked, "the limit beats the grant");
    assert_eq!(send_refusal(h.rig.store.household(), &one(child), None, now()), Some(CHAT_OFF));
    let hearing = h.hearing(one(child), book);
    assert!(!hearing.keeps(ChatWireKind::Player, Some(kin.to_bytes())), "nothing is heard at Blocked");
    assert!(!hearing.keeps(ChatWireKind::Room, Some(kin.to_bytes())));
    assert!(hearing.heard(&system(crate::chat_ui::CHAT_TOO_FAST_LINE)).is_some(), "a refusal still reaches the player");

    // The machine-wide line reaches every persona.
    let sibling = Keys::generate().public_key();
    h.rig.add(&h.admin, Body::Approve { subject: sibling, contact: None }).unwrap();
    assert_eq!(h.level(&sibling, None), CommsLevel::Approved);
    h.limit(None, &[Limit::TypedChat]);
    assert_eq!(h.level(&sibling, None), CommsLevel::Blocked);
}

#[test]
fn a_client_drops_a_delivered_line_from_a_non_contact() {
    let mut open = Rig::new("g3b-filter-open");
    let me = Keys::generate().public_key();
    let [kin, ken, visit, unknown] = [(); 4].map(|_| Keys::generate().public_key().to_bytes());
    let book = vec![friend(kin, Tier::Kin), friend(ken, Tier::Ken), friend(visit, Tier::Stranger)];
    let hearing = Hearing::of(open.store.household(), &one(me), book, None, now());
    assert!(hearing.keeps(ChatWireKind::Player, Some(kin)));
    assert!(hearing.keeps(ChatWireKind::Player, Some(ken)), "a hear-only row hears");
    assert!(!hearing.keeps(ChatWireKind::Player, Some(visit)), "a visit row is not a contact");
    assert!(!hearing.keeps(ChatWireKind::Player, Some(unknown)), "not in the book");
    assert!(!hearing.keeps(ChatWireKind::Player, None), "a player line with no speaker");
    assert!(hearing.keeps(ChatWireKind::Player, Some(me.to_bytes())), "the server's echo of my own line");
    assert!(hearing.keeps(ChatWireKind::Room, Some(unknown)), "the world room is untouched");
    assert!(hearing.heard(&system(crate::chat_ui::ROOM_ATTACHED_LINE)).is_some());

    // A child's contact counts only once an admin has said yes.
    let mut h = administered("g3b-filter-child");
    let friend_pk = Keys::generate().public_key();
    let book = vec![friend(friend_pk.to_bytes(), Tier::Kith)];
    let child = h.child;
    assert!(!h.hearing(one(child), book.clone()).keeps(ChatWireKind::Player, Some(friend_pk.to_bytes())));
    h.rig.add(&h.admin, Body::Approve { subject: child, contact: Some(friend_pk) }).unwrap();
    assert!(h.hearing(one(child), book).keeps(ChatWireKind::Player, Some(friend_pk.to_bytes())));
}

#[test]
fn a_shared_screen_takes_the_tightest_seat() {
    let mut h = administered("g3b-shared");
    let child = h.child;
    let kin = Keys::generate().public_key();
    h.rig.add(&h.admin, Body::Approve { subject: child, contact: Some(kin) }).unwrap();
    let book = vec![friend(kin.to_bytes(), Tier::Kin)];
    let single = one(child);
    let shared = Screen { owner: Some(child), seats: 2 };
    let hh = h.rig.store.household();
    assert_eq!(screen_level(hh, &single, None, now()), CommsLevel::Approved);
    assert_eq!(screen_level(hh, &shared, None, now()), CommsLevel::Blocked, "a seat with no persona has no chat");
    assert_eq!(send_refusal(hh, &single, None, now()), None);
    assert_eq!(send_refusal(hh, &shared, None, now()), Some(SHARED_SCREEN));
    assert!(h.hearing(single, book.clone()).keeps(ChatWireKind::Player, Some(kin.to_bytes())));
    let hearing = h.hearing(shared, book);
    assert!(!hearing.keeps(ChatWireKind::Player, Some(kin.to_bytes())), "no line on a shared screen");
    assert!(!hearing.keeps(ChatWireKind::Room, Some(kin.to_bytes())));
    assert!(hearing.heard(&system(crate::chat_ui::ROOM_ATTACHED_LINE)).is_some());

    // On a machine with no admin too, and whatever grant seat 0 holds.
    h.rig.grant(&h.admin, Some(child), Capability::ChatAnyone, GrantScope::Standing).unwrap();
    assert_eq!(screen_level(h.rig.store.household(), &shared, None, now()), CommsLevel::Blocked);
    let mut open = Rig::new("g3b-shared-open");
    let me = Keys::generate().public_key();
    assert_eq!(screen_level(open.store.household(), &Screen { owner: Some(me), seats: 3 }, None, now()), CommsLevel::Blocked);
}

#[test]
fn an_unidentified_seat_hides_all_chat_and_history() {
    let mut h = administered("g3b-unidentified");
    let kin = Keys::generate().public_key();
    let book = vec![friend(kin.to_bytes(), Tier::Kin)];
    let signed_out = Screen { owner: None, seats: 1 };
    assert!(signed_out.has_unidentified_seat());
    assert_eq!(screen_level(h.rig.store.household(), &signed_out, None, now()), CommsLevel::Blocked);
    assert!(!h.hearing(signed_out, book).keeps(ChatWireKind::Player, Some(kin.to_bytes())));

    let said = || {
        vec![
            line(ChatLineKind::Player, "Kin: hello"),
            line(ChatLineKind::Room, "Mum: dinner"),
            line(ChatLineKind::Echo, "my own line"),
            line(ChatLineKind::System, "World saved"),
        ]
    };
    let chat_with = |log: Vec<ChatLine>| ChatState { log, ..ChatState::new() };
    let mut seen = SeatsSeen::default();
    let mut chat = chat_with(said());
    seen.note(one(h.child), &mut chat);
    seen.note(one(h.child), &mut chat);
    assert_eq!(chat.log.len(), 4, "the same seats keep their history");
    seen.note(Screen { owner: Some(h.child), seats: 2 }, &mut chat);
    assert_eq!(chat.log.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["World saved"], "a second seat sat down");
    let mut chat = chat_with(said());
    seen.note(Screen { owner: None, seats: 2 }, &mut chat);
    assert_eq!(chat.log.len(), 1, "seat 0 signed out");
    let mut chat = chat_with(said());
    seen.note(one(Keys::generate().public_key()), &mut chat);
    assert_eq!(chat.log.len(), 1, "another persona sat down at seat 0");
}

/// R3 (D-R9): a screen with no verified owner sends no chat from here, whatever the server would
/// say; one with an owner and no limit still sends.
#[test]
fn a_screen_with_no_verified_owner_sends_nothing() {
    let mut h = administered("r3-no-owner");
    let hh = h.rig.store.household();
    let signed_out = Screen { owner: None, seats: 1 };
    assert_eq!(send_refusal(hh, &signed_out, None, now()), Some(SHARED_SCREEN), "signed out on one seat");
    assert_eq!(send_refusal(hh, &Screen { owner: None, seats: 2 }, None, now()), Some(SHARED_SCREEN));
    assert_eq!(send_refusal(hh, &one(h.child), None, now()), None, "control: a signed-in player may");
    // On a machine with no admin too.
    let mut open = Rig::new("r3-no-owner-open");
    assert_eq!(send_refusal(open.store.household(), &signed_out, None, now()), Some(SHARED_SCREEN));
}

/// R3: when the seats or the owner change, what the last player typed is forgotten as well as
/// shown: the up-arrow recall, its cursor and any draft.
#[test]
fn a_new_seat_cannot_recall_the_last_players_lines() {
    let child = Keys::generate().public_key();
    let typed = || {
        let mut chat = ChatState::new();
        chat.push_history("my secret line".to_string());
        chat.push_history("/help".to_string());
        chat.history_cursor = Some(0);
        chat.input = "half a thought".to_string();
        chat
    };
    let mut seen = SeatsSeen::default();
    let mut chat = typed();
    seen.note(one(child), &mut chat);
    seen.note(one(child), &mut chat);
    assert_eq!(chat.history.len(), 2, "the same player keeps their recall");
    assert_eq!(chat.input, "half a thought", "and their draft");

    for (what, next) in [
        ("a second seat sat down", Screen { owner: Some(child), seats: 2 }),
        ("seat 0 signed out", Screen { owner: None, seats: 1 }),
        ("another persona sat down", one(Keys::generate().public_key())),
    ] {
        let mut seen = SeatsSeen::default();
        let mut chat = typed();
        seen.note(one(child), &mut chat);
        seen.note(next, &mut chat);
        assert!(chat.history.is_empty(), "{what}: the recall is gone");
        assert_eq!(chat.history_cursor, None, "{what}: and its cursor");
        assert!(chat.input.is_empty(), "{what}: and the draft");
        assert_eq!(chat.history_prev(), None, "{what}: up-arrow brings nothing back");
    }
}

#[test]
fn the_grown_up_panel_limit_holds_at_its_draw_site_and_switch() {
    let mut h = administered("g3b-grownup");
    let child = h.child;
    let seats = SeatLimits::of(h.rig.store.household(), Some(&child));
    assert!(seats.allows(0, Limit::GrownUpPanel) && seats.allows(1, Limit::GrownUpPanel));
    assert!(crate::tally_ui::grownup_panel_shown(true, true, seats.allows(0, Limit::GrownUpPanel)));

    h.limit(Some(child), &[Limit::GrownUpPanel]);
    let seats = SeatLimits::of(h.rig.store.household(), Some(&child));
    assert!(!seats.allows(0, Limit::GrownUpPanel), "the child's own limit");
    assert!(!crate::tally_ui::grownup_panel_shown(true, true, seats.allows(0, Limit::GrownUpPanel)));
    assert!(seats.allows(1, Limit::GrownUpPanel), "a seat with no persona takes the machine-wide limits");
    assert!(crate::tally_ui::grownup_panel_shown(true, true, seats.allows(1, Limit::GrownUpPanel)));
    assert!(!crate::tally_ui::grownup_panel_shown(true, false, true), "the device's switch still counts");
    assert!(!crate::tally_ui::grownup_panel_shown(false, true, true), "and F3");

    h.limit(None, &[Limit::GrownUpPanel]);
    let seats = SeatLimits::of(h.rig.store.household(), Some(&child));
    assert!(!seats.allows(1, Limit::GrownUpPanel), "the machine-wide line");
    let signed_out = SeatLimits::of(h.rig.store.household(), None);
    assert!(!signed_out.allows(0, Limit::GrownUpPanel), "seat 0 signed out takes the machine-wide limits");
    assert!(!SeatLimits::default().allows(0, Limit::GrownUpPanel), "closed before the household is read");
}

#[test]
fn the_railway_plans_and_guests_limits_are_stored_and_shown() {
    let mut h = administered("g3b-stored");
    let child = h.child;
    h.limit(Some(child), &[Limit::Railway, Limit::PlansIn, Limit::PlansOut]);
    h.rig
        .add(&h.admin, Body::Limits { subject: None, off: Default::default(), guests: Some(capability::GuestLevel::Off) })
        .unwrap();
    h.rig.restart();
    let hh = h.rig.store.household();
    let me = PlayerRef::Persona(child);
    for limit in [Limit::Railway, Limit::PlansIn, Limit::PlansOut] {
        assert!(!capability::allowed(hh, &me, limit), "{limit:?} kept across a restart");
        assert!(!limit.line().is_empty(), "{limit:?} has its line to show");
    }
    assert_eq!(capability::guest_level(hh), capability::GuestLevel::Off);
    assert!(!capability::GuestLevel::Off.line().is_empty());
    // The railway limit also turns its step-up line off.
    h.rig.grant(&h.admin, Some(child), Capability::TravelBeyondContacts, GrantScope::Standing).unwrap();
    assert!(!h.rig.can(me, Capability::TravelBeyondContacts));
}

/// The 2026-12 security review (B2 path 2, A2 path 2): a host labels its own words as the game's by
/// sending them as a `System` line. A screen shows a `System` line only when its words are words
/// this build itself sends as the game's, and then in its own copy of them; any other words are a
/// player's with no speaker on record, which no level hears. So no host-written words reach a
/// `Blocked` screen this way, and none sits in the history as a system line after the seats change.
#[test]
fn a_blocked_screen_drops_a_free_text_system_line() {
    let mut h = administered("sec-system-free-text");
    let child = h.child;
    let kin = Keys::generate().public_key();
    h.rig.add(&h.admin, Body::Approve { subject: child, contact: Some(kin) }).unwrap();
    let book = vec![friend(kin.to_bytes(), Tier::Kin)];
    let free = system("meet me at the oak after school");
    let approved = h.hearing(one(child), book.clone());
    assert_eq!(approved.level(), CommsLevel::Approved);
    assert_eq!(approved.heard(&free), None, "not at Approved either: no speaker is on record");
    h.limit(Some(child), &[Limit::TypedChat]);
    let blocked = h.hearing(one(child), book);
    assert_eq!(blocked.level(), CommsLevel::Blocked);
    assert_eq!(blocked.heard(&free), None);
    // The build's own lines still reach the player, as this build writes them.
    for words in [
        crate::chat_ui::ROOM_ATTACHED_LINE,
        crate::chat_ui::ROOM_DETACHED_LINE,
        crate::chat_ui::ROOM_SHARED_ON_JOIN_LINE,
        crate::chat_ui::CHAT_NEEDS_SIGN_IN_LINE,
        crate::chat_ui::CHAT_TOO_FAST_LINE,
        crate::chat_ui::OPERATOR_NEEDS_DIRECT_LINE,
        crate::comms::ChatReject::TooLong.message(),
    ] {
        assert_eq!(blocked.heard(&system(words)), Some(Heard::Game(words.into())), "{words}");
    }
    // A known line with anything added is not the game's.
    assert_eq!(blocked.heard(&system(&format!("{} Meet me.", crate::chat_ui::ROOM_ATTACHED_LINE))), None);
    // A Player line from nobody is no way round it.
    assert_eq!(blocked.heard(&delivery(ChatWireKind::Player, None, "System", "meet me", false)), None);
}

/// The 2026-12 security review (C1 path 2): the host chooses a line's kind, so a stranger's words
/// called a room line reach an `Approved` screen only while the line says the world's chat is
/// shared with a room (and so the room notice is on the screen).
#[test]
fn an_approved_screen_drops_a_room_line_when_no_room_is_shared() {
    let mut open = Rig::new("sec-room-unshared");
    let me = Keys::generate().public_key();
    let stranger = Keys::generate().public_key().to_bytes();
    let hearing = Hearing::of(open.store.household(), &one(me), Vec::new(), None, now());
    assert_eq!(hearing.level(), CommsLevel::Approved);
    assert_eq!(hearing.heard(&delivery(ChatWireKind::Room, Some(stranger), "Mum", "hi", false)), None);
    let shared = hearing.heard(&delivery(ChatWireKind::Room, Some(stranger), "Mum", "hi", true));
    assert!(matches!(shared, Some(Heard::Said { room: true, .. })), "a shared room's line is kept: {shared:?}");
}

/// The 2026-12 security review (A2 path 1): the host writes a line's speaker name. A speaker this
/// screen's book holds is shown by the book's name for that key; anyone else by the host's name,
/// cleaned and cut to one display line.
#[test]
fn a_delivered_line_shows_the_books_name_for_a_known_key() {
    let mut open = Rig::new("sec-book-name");
    let me = Keys::generate().public_key();
    let kin = Keys::generate().public_key().to_bytes();
    let mut row = friend(kin, Tier::Kin);
    row.display_name = Some("Mum".to_string());
    let hearing = Hearing::of(open.store.household(), &one(me), vec![row], None, now());
    let heard = hearing.heard(&delivery(ChatWireKind::Player, Some(kin), "Mum2", "dinner", false));
    assert!(matches!(&heard, Some(Heard::Said { name, text, .. }) if name == "Mum" && text == "dinner"), "{heard:?}");
    // My own echo keeps its name, cleaned: the book holds no row for me.
    let mine = hearing.heard(&delivery(ChatWireKind::Player, Some(me.to_bytes()), "Me\u{202E}x", "hi", false));
    assert!(matches!(&mine, Some(Heard::Said { name, .. }) if name == "Mex"), "{mine:?}");
}

/// The 2026-12 security review (C1 path 1): words an honest host refuses at send (a line break or
/// another control character) are dropped on arrival, so a host can't draw two lines as one.
#[test]
fn a_delivered_line_with_a_control_character_is_dropped() {
    let mut open = Rig::new("sec-control-char");
    let me = Keys::generate().public_key();
    let kin = Keys::generate().public_key().to_bytes();
    let hearing = Hearing::of(open.store.household(), &one(me), vec![friend(kin, Tier::Kin)], None, now());
    assert!(hearing.heard(&delivery(ChatWireKind::Player, Some(kin), "Friend", "hi", false)).is_some(), "control");
    assert_eq!(hearing.heard(&delivery(ChatWireKind::Player, Some(kin), "Friend", "hi\n[1] said x", false)), None);
    assert_eq!(hearing.heard(&delivery(ChatWireKind::Player, Some(kin), "Friend", "   ", false)), None);
}

/// The 2026-12 security review (D11 after the merge): the visit-record notice has one number the host
/// chooses. Its shape is matched, the number is bounded, and the screen shows this build's own words.
#[test]
fn the_visit_record_notice_is_shown_by_its_shape_and_nothing_else_gets_through() {
    use crate::chat_ui::{session_record_days, session_record_line, SESSION_RECORD_LONG_LINE, SESSION_RECORD_MAX_DAYS};
    let mut h = administered("d11-shape");
    let child = h.child;
    h.limit(Some(child), &[Limit::TypedChat]);
    let blocked = h.hearing(one(child), vec![]);
    assert_eq!(blocked.level(), CommsLevel::Blocked);
    for days in [0, 1, 7, 30, 365, SESSION_RECORD_MAX_DAYS] {
        let words = session_record_line(days);
        assert_eq!(session_record_days(&words), Some(days));
        assert_eq!(blocked.heard(&system(&words)), Some(Heard::Game(words.clone().into())), "{words}");
    }
    assert_eq!(session_record_line(1), "This server keeps a record of when you join and leave, for 1 day.");
    assert_eq!(session_record_line(SESSION_RECORD_MAX_DAYS + 1), SESSION_RECORD_LONG_LINE);
    assert_eq!(blocked.heard(&system(SESSION_RECORD_LONG_LINE)), Some(Heard::Game(SESSION_RECORD_LONG_LINE.into())));
    let base = "This server keeps a record of when you join and leave, for ";
    for bad in [
        format!("{base}36501 days."),
        format!("{base}99999 days."),
        format!("{base}007 days."),
        format!("{base}+7 days."),
        format!("{base} 7 days."),
        format!("{base}7days."),
        format!("{base}7 days. Meet me at spawn."),
        format!("{base}meet me days."),
        format!("{base}1 days."),
        format!("{base}2 day."),
        format!("{base}\u{0663} days."),
        format!("{base}4294967296 days."),
        format!("{base} days."),
    ] {
        assert_eq!(session_record_days(&bad), None, "{bad}");
        assert_eq!(blocked.heard(&system(&bad)), None, "{bad}");
    }
}
