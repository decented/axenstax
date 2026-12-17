//! Guardian copy — a child's own conversation, sent to their guardian's key.
//!
//! What this is, precisely: when a guardian has turned it on, **the child's own
//! client** sends both directions of **the child's own conversation** to the
//! guardian's key as NIP-17, over the family's own relays.
//!
//! Three boundaries, all deliberate:
//!
//! - **Child → guardian only.** No room, no keeper, nothing AxeNStax operates in
//!   the middle. Nothing is logged anywhere we run (world-chat spec §3.4, and
//!   red line 3 in `CLAUDE.md`).
//! - **The child's own conversation, not the world's.** What they said, and what
//!   was said to them. A copy is a record of the child's exposure — not
//!   surveillance of everyone else who happens to be in the world. Other
//!   players have not consented to anything and must not be swept up.
//! - **The child always knows.** A persistent, non-dismissable indicator while
//!   copy is on. A child who does not know they are being copied is being
//!   surveilled; a child who knows is being parented. This is a requirement, not
//!   a nicety, and it is also what makes the feature defensible.
//!
//! Native only: the web build has no chat. Who turns it on is the household admin (Tier 3 S10a): a
//! signed `chat-copy` record ([`crate::admin::Body::ChatCopy`]) read by
//! [`crate::capability::chat_copy`] for the persona signed in (seat 0). GC-1 wires it: the game
//! feeds a [`Copier`] the seat's said and heard lines, batches them, and on a full batch or on
//! leaving the world sends one NIP-17 gift wrap (NIP-59, sealed by this install's runtime key to
//! the guardian's key, NIP-40 expiration 30 days out) to the record's relays on a worker thread.
//! Leaving a world only queues work. The app's final exit gives outstanding
//! batches a bounded chance to finish. Relay acceptance cannot prove receipt.

#![cfg(not(target_arch = "wasm32"))]

mod pending;

use std::time::Duration;

/// Which way a copied line went, from the child's point of view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// The child said it.
    Said,
    /// Somebody said it to the child.
    Heard,
}

impl Direction {
    fn as_str(self) -> &'static str {
        match self {
            Direction::Said => "said",
            Direction::Heard => "heard",
        }
    }
}

/// One line of the child's conversation, as it will be copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopiedLine {
    pub direction: Direction,
    /// The other party's npub-able pubkey, hex. For `Said`, who it went to; for
    /// `Heard`, who it came from.
    pub counterpart: String,
    /// Their display name at the time, for a guardian's readability. Never
    /// trusted for identity — the pubkey is the identity.
    pub counterpart_name: String,
    pub text: String,
    /// Server tick, so a guardian sees ordering without us shipping a clock.
    pub at_tick: u64,
}

/// How many lines to gather before sending one batch.
///
/// Batching is not an optimisation for its own sake: one relay event per chat
/// line would make a child's typing rhythm visible to anyone watching relay
/// traffic, and would put a burst of events on somebody else's relay every time
/// a ten-year-old gets excited.
pub const BATCH_LINES: usize = 20;

/// A pending batch. Flushed when it fills, and on leaving the world — a copy
/// that only arrives when the buffer happens to fill is a copy with gaps.
#[derive(Clone, Debug, Default)]
pub struct CopyBuffer {
    lines: Vec<CopiedLine>,
}

impl CopyBuffer {
    #[cfg(test)]
    pub fn new() -> Self {
        CopyBuffer { lines: Vec::new() }
    }

    /// Add a line. Returns the batch to send if this filled it.
    pub fn push(&mut self, line: CopiedLine) -> Option<Vec<CopiedLine>> {
        self.lines.push(line);
        if self.lines.len() >= BATCH_LINES {
            Some(std::mem::take(&mut self.lines))
        } else {
            None
        }
    }

    /// Take whatever is pending. Call on world exit.
    pub fn flush(&mut self) -> Vec<CopiedLine> {
        std::mem::take(&mut self.lines)
    }

    #[cfg(test)]
    pub fn pending(&self) -> usize {
        self.lines.len()
    }
}

/// The body of one copy batch: plain, readable text, because a guardian is the
/// reader and they should not need a tool to make sense of it.
///
/// Deliberately not JSON. A parent opening this in whatever NIP-17 client they
/// use should be able to read it directly; a machine-readable format would
/// serve us and not them.
///
/// The batch is sealed by this install's runtime key (the player's sign-in pairing cannot sign
/// gift wraps), so the body names whose chat it is: the persona's npub, which the guardian set
/// the copy line for. A batch goes as [`copy_bodies`] (the same text, split to fit); this whole form is
/// what the tests compare it with.
#[cfg(test)]
pub fn build_copy_body(world: &str, subject: &str, lines: &[CopiedLine]) -> String {
    let mut out = copy_header(world, subject);
    for line in lines {
        out.push_str(&copy_row(line));
    }
    out
}

fn copy_header(world: &str, subject: &str) -> String {
    format!("World chat copy — {}\nPlayer: {}\n\n", one_line(world), one_line(subject))
}

fn copy_row(line: &CopiedLine) -> String {
    format!(
        "[{}] {} {}: {}\n",
        line.at_tick,
        line.direction.as_str(),
        one_line(&line.counterpart_name),
        one_line(&line.text)
    )
}

/// `text` as it may stand inside one row of a copy (the 2026-12 security review): a row ends at its
/// line break, so words with a line break of their own could pose as a second row (a line the child
/// never said or heard). Every line break (a sign's lines, or one a host slipped into a name) is
/// written as " / ", and every other control, bidirectional or invisible character as U+FFFD, so
/// the grown-up sees that something was there.
fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' | '\r' | '\u{0085}' | '\u{2028}' | '\u{2029}' | '\u{000B}' | '\u{000C}' => out.push_str(" / "),
            c if crate::display_text::is_hidden(c) => out.push('\u{FFFD}'),
            c => out.push(c),
        }
    }
    out
}

/// The most a batch's body may take once written as a JSON string (the rumor's `content`). The body is
/// encrypted twice (NIP-44 for the seal, then for the gift wrap), each time padded (at most an eighth
/// more) and base64-encoded (a third more) inside an event; NIP-44 takes at most 65,535 bytes of
/// plaintext. 32 KiB of escaped body grows to under 50 KiB of seal before the wrap's encryption, with
/// room for the events' tags, keys and signatures.
pub const MAX_BODY_JSON_BYTES: usize = 32 * 1024;

/// The length of `text` written as a JSON string (as the rumor's content is), quotes included.
fn json_len(text: &str) -> usize {
    serde_json::to_string(text).map_or(usize::MAX, |j| j.len())
}

/// Split one copied row too long for a body into pieces that fit (Tier 3 books: a book's pages can be long),
/// in order, cut at character boundaries; each piece but the last says it continues.
fn split_row(row: &str, room: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    for ch in row.chars() {
        piece.push(ch);
        if json_len(&piece) + json_len(" (continued)\n") > room {
            piece.pop();
            pieces.push(format!("{piece} (continued)\n"));
            piece = ch.to_string();
        }
    }
    if !piece.is_empty() {
        pieces.push(piece);
    }
    pieces
}

/// The bodies one batch is sent as (review finding 7): the rows in order, as few bodies as fit, each at most
/// [`MAX_BODY_JSON_BYTES`] as a JSON string, so no batch is too big to seal and none is dropped. A row too
/// long for a body of its own is cut into pieces ([`split_row`]); nothing is left out.
pub fn copy_bodies(world: &str, subject: &str, lines: &[CopiedLine]) -> Vec<String> {
    let header = copy_header(world, subject);
    let room = MAX_BODY_JSON_BYTES.saturating_sub(json_len(&header));
    let mut bodies = Vec::new();
    let mut body = header.clone();
    for line in lines {
        for row in split_row(&copy_row(line), room) {
            let mut next = body.clone();
            next.push_str(&row);
            if json_len(&next) > MAX_BODY_JSON_BYTES && body != header {
                bodies.push(std::mem::replace(&mut body, header.clone()));
                body.push_str(&row);
            } else {
                body = next;
            }
        }
    }
    if body != header || bodies.is_empty() {
        bodies.push(body);
    }
    bodies
}

// The indicator text the child sees is `crate::chat_ui::COPY_INDICATOR` (drawn on the chat panel).

/// How long a relay may keep a copy batch (NIP-40 `expiration`): 30 days.
pub const COPY_EXPIRES_SECS: u64 = 30 * 24 * 60 * 60;

/// The name a copied `said` line gives for who heard it: world chat goes to everyone nearby the
/// server let hear it, never to one person.
pub const SAID_TO: &str = "everyone nearby";

/// The line the child said, as copied.
pub fn said_line(text: &str, at_tick: u64) -> CopiedLine {
    CopiedLine {
        direction: Direction::Said,
        counterpart: String::new(),
        counterpart_name: SAID_TO.to_string(),
        text: text.to_string(),
        at_tick,
    }
}

/// The name a copied written line gives for who reads it: a sign or a book is read by whoever comes
/// to it (Tier 3 books).
pub const WRITTEN_FOR: &str = "anyone who reads it";

/// Words the child wrote where other players can read them (Tier 3 books: a sign's text, a book they
/// signed), copied as said: `what` says what they did ("wrote a sign").
pub fn written_line(what: &str, text: &str, at_tick: u64) -> CopiedLine {
    CopiedLine {
        direction: Direction::Said,
        counterpart: String::new(),
        counterpart_name: WRITTEN_FOR.to_string(),
        text: format!("({what}) {text}"),
        at_tick,
    }
}

/// A line delivered to the child, as copied: a player's (or a room's) line said to them, as the
/// child's screen showed it ([`crate::chat_rules::Hearing::heard`]). The game's own lines are the
/// game talking, not a conversation, and are not copied; a host's words it labelled as the game's
/// are not the game's, so they never reach the screen as a game line (`chat_rules::game_line`).
pub fn heard_line(heard: &crate::chat_rules::Heard, at_tick: u64) -> Option<CopiedLine> {
    let crate::chat_rules::Heard::Said { from, name, text, .. } = heard else { return None };
    Some(CopiedLine {
        direction: Direction::Heard,
        counterpart: from.map(hex::encode).unwrap_or_default(),
        counterpart_name: name.clone(),
        text: text.clone(),
        at_tick,
    })
}

/// One batch on its way: who it is sealed to, where it goes, and its readable body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgoing {
    pub to: nostr::PublicKey,
    pub relays: Vec<String>,
    pub body: String,
    /// Whose chat it is (npub): the copy carries this player's attestation of the sealing key.
    pub subject: String,
}

/// The copy for the seat signed in: the line in force (from the household watch), the pending
/// batch, and where a full batch goes. Owned by `GameState`.
#[derive(Default)]
pub struct Copier {
    line: Option<(nostr::PublicKey, Vec<String>)>,
    buffer: CopyBuffer,
    world: String,
    /// Whose chat this is (npub), named in each batch.
    subject: String,
    jobs: pending::Pending,
    /// Tests can simulate a slow delivery without ever contacting a real relay.
    #[cfg(test)]
    test_send: Option<Box<dyn FnOnce(Outgoing) -> pending::Outcome + Send>>,
    /// Test builds keep what would have been sent instead of contacting relays.
    #[cfg(test)]
    pub(crate) sent: Vec<Outgoing>,
}

impl Copier {
    /// Follow the household's copy line. A change of guardian or relays, or turning it off, first
    /// sends what was gathered under the old line (it was copied while the child was told so).
    pub fn set_line(&mut self, line: Option<&(nostr::PublicKey, Vec<String>)>) {
        // The household watch runs once per frame. Reap completed sends
        // even after copy is switched off or a world was left for the lobby.
        self.jobs.collect(Duration::ZERO);
        if self.line.as_ref() == line {
            return;
        }
        self.flush();
        self.line = line.cloned();
    }

    /// Whether copy is on (the HUD indicator shows exactly while it is).
    pub fn is_on(&self) -> bool {
        self.line.is_some()
    }

    /// The world the copied lines come from, named in each batch.
    pub fn set_world(&mut self, world: &str) {
        self.world = world.to_string();
    }

    /// The persona whose chat is copied (npub), named in each batch.
    pub fn set_subject(&mut self, npub: &str) {
        self.subject = npub.to_string();
    }

    /// Copy one line, if copy is on; a full batch is sent.
    pub fn copy(&mut self, line: CopiedLine) {
        if self.line.is_none() {
            return;
        }
        if let Some(batch) = self.buffer.push(line) {
            self.send(batch);
        }
    }

    /// Send whatever is pending (leaving the world, or the line changing).
    pub fn flush(&mut self) {
        let batch = self.buffer.flush();
        if !batch.is_empty() {
            self.send(batch);
        }
    }

    #[cfg(test)]
    pub fn pending(&self) -> usize {
        self.buffer.pending()
    }

    fn send(&mut self, batch: Vec<CopiedLine>) {
        let Some((to, relays)) = self.line.clone() else { return };
        for body in copy_bodies(&self.world, &self.subject, &batch) {
            let out = Outgoing { to, relays: relays.clone(), body, subject: self.subject.clone() };
            #[cfg(test)]
            let deliver = {
                self.sent.push(out.clone());
                let Some(deliver) = self.test_send.take() else { continue };
                deliver
            };
            #[cfg(not(test))]
            let deliver = publish;
            self.jobs.start(move || deliver(out));
        }
    }

    /// Each part has its own receipt, but all share one exit deadline.
    /// World changes and failed closes never wait on the network.
    pub(crate) fn finish_within(&mut self, grace: Duration) {
        self.flush();
        if self.jobs.collect(grace.min(Duration::from_secs(2))).waiting != 0 {
            log::warn!("[guardian-copy] quitting with publication still pending");
        }
    }
}

/// Seal `body` to `to` as a NIP-17 direct message (kind 14 rumor, NIP-59 seal and gift wrap) signed
/// by `keys`, with a NIP-40 expiration [`COPY_EXPIRES_SECS`] after `now` on the rumor and the wrap.
/// The rumor carries `attestation` ([`copy_attestation`]) in an [`ATTESTATION_TAG`] tag.
pub async fn wrap_batch(
    keys: &nostr::Keys,
    to: &nostr::PublicKey,
    body: &str,
    attestation: Option<&nostr::Event>,
    now: u64,
) -> Result<nostr::Event, String> {
    use nostr::{EventBuilder, JsonUtil, Tag, TagKind, Timestamp};
    let expires = Timestamp::from(now + COPY_EXPIRES_SECS);
    // The 2026-12 security review: the player's attestation of the sealing key, inside the encryption.
    let attested = attestation.map(|ev| Tag::custom(TagKind::custom(ATTESTATION_TAG), [ev.as_json()]));
    let rumor = EventBuilder::private_msg_rumor(*to, body)
        .tags([Tag::expiration(expires)].into_iter().chain(attested))
        .custom_created_at(Timestamp::from(now))
        .build(keys.public_key());
    EventBuilder::gift_wrap(keys, to, rumor, [Tag::expiration(expires)]).await.map_err(|e| e.to_string())
}

/// The npub the copies from this install are sealed by (this install's runtime key), read once a
/// run, for the admin page's "Copies are sent from ..." line. `None` when the key can't be read.
pub fn sender_npub() -> Option<String> {
    static SENDER: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    SENDER
        .get_or_init(|| {
            use nostr::ToBech32;
            let keys = crate::runtime_identity::load_or_mint_runtime(&crate::runtime_identity::runtime_key_path()).ok()?;
            keys.public_key().to_bech32().ok()
        })
        .clone()
}

/// The tag a copy's rumor carries the player's attestation of the sealing key in (its content is the
/// kind-30420 event as JSON).
pub const ATTESTATION_TAG: &str = "attestation";

/// The attestation a copy carries: `stored` (this install's, `runtime_identity::attestation_path`)
/// only when it verifies at `now` for `runtime` (the key that seals the copy) and is signed by
/// `subject` (the player the copy is about); otherwise none, rather than one naming someone else.
pub fn copy_attestation(stored: Option<nostr::Event>, runtime: &nostr::PublicKey, subject: &nostr::PublicKey, now: u64) -> Option<nostr::Event> {
    let ev = stored?;
    let persona = crate::runtime_identity::verify_player_attestation(&ev, runtime, nostr::Timestamp::from(now)).ok()?;
    (persona == *subject).then_some(ev)
}

/// Seal once and try every family relay concurrently so a stalled first
/// connection cannot prevent the others being tried. Never log the relay
/// address, the response text, the recipient or the message.
#[cfg(not(test))]
fn publish(out: Outgoing) -> pending::Outcome {
    use crate::server_identity::admin_relay::{PublishReceipt, publish_event};
    use nostr::JsonUtil;
    let keys = crate::runtime_identity::load_or_mint_runtime(&crate::runtime_identity::runtime_key_path())
        .map_err(|_| ())?;
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| ())?;
    rt.block_on(async move {
        let now = nostr::Timestamp::now().as_secs();
        let attestation = nostr::PublicKey::parse(&out.subject).ok().and_then(|subject| {
            let stored = crate::runtime_identity::load_attestation(&crate::runtime_identity::attestation_path());
            copy_attestation(stored, &keys.public_key(), &subject, now)
        });
        let ev = wrap_batch(&keys, &out.to, &out.body, attestation.as_ref(), now).await.map_err(|_| ())?;
        let json = ev.as_json();
        let results = futures_util::future::join_all(out.relays.iter().map(|relay| {
            tokio::time::timeout(Duration::from_secs(6), publish_event(relay, &json))
        })).await;
        let mut outcome = Err(());
        for result in results {
            match result {
                Ok(Ok(PublishReceipt::Accepted)) => return Ok(PublishReceipt::Accepted),
                Ok(Ok(PublishReceipt::Unconfirmed)) | Err(_) => outcome = Ok(PublishReceipt::Unconfirmed),
                Ok(Err(_)) => {}
            }
        }
        outcome
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_written_line_is_copied_as_said_and_names_what_was_written() {
        let l = super::written_line("wrote a sign", "Keep out", 7);
        assert_eq!(l.direction, super::Direction::Said);
        assert_eq!(l.counterpart_name, super::WRITTEN_FOR);
        assert_eq!(l.text, "(wrote a sign) Keep out");
        assert_eq!(l.at_tick, 7);
    }

    use super::*;

    fn line(direction: Direction, text: &str, tick: u64) -> CopiedLine {
        CopiedLine {
            direction,
            counterpart: "a".repeat(64),
            counterpart_name: "Pal".to_string(),
            text: text.to_string(),
            at_tick: tick,
        }
    }

    #[test]
    fn a_batch_flushes_when_it_fills() {
        let mut buf = CopyBuffer::new();
        for i in 0..(BATCH_LINES - 1) {
            assert!(buf.push(line(Direction::Said, "hi", i as u64)).is_none());
        }
        let batch = buf
            .push(line(Direction::Said, "last", 99))
            .expect("the batch should flush when full");
        assert_eq!(batch.len(), BATCH_LINES);
        assert_eq!(buf.pending(), 0, "buffer is emptied by a flush");
    }

    /// A copy that only arrives when the buffer happens to fill is a copy with
    /// gaps — the common case is a child playing for ten minutes and saying
    /// three things.
    #[test]
    fn a_partial_batch_is_still_flushed_on_exit() {
        let mut buf = CopyBuffer::new();
        buf.push(line(Direction::Said, "bye", 1));
        buf.push(line(Direction::Heard, "see you", 2));
        let batch = buf.flush();
        assert_eq!(batch.len(), 2);
        assert_eq!(buf.pending(), 0);
        assert!(buf.flush().is_empty(), "flushing twice sends nothing twice");
    }

    /// Both directions are copied — what the child said and what was said to
    /// them. A copy of only one half would misrepresent a conversation.
    #[test]
    fn the_body_carries_both_directions_readably() {
        let body = build_copy_body(
            "Home",
            "npub1child",
            &[
                line(Direction::Heard, "want to build?", 10),
                line(Direction::Said, "yes!", 12),
            ],
        );
        assert!(body.contains("World chat copy — Home"));
        assert!(body.contains("Player: npub1child"), "the body names whose chat it is");
        assert!(body.contains("heard Pal: want to build?"));
        assert!(body.contains("said Pal: yes!"));
    }

    #[test]
    fn an_empty_batch_still_names_the_world() {
        let body = build_copy_body("Home", "npub1child", &[]);
        assert!(body.contains("Home"));
    }

    /// The indicator has to be readable by the child it is about.
    #[test]
    fn the_indicator_is_plain_and_says_who_sees_it() {
        assert!(crate::chat_ui::COPY_INDICATOR.to_lowercase().contains("grown-up"));
        assert!(crate::chat_ui::COPY_INDICATOR.len() < 48, "must fit a HUD line");
    }

    fn said(from: &str, text: &str) -> crate::chat_rules::Heard {
        crate::chat_rules::Heard::Said {
            room: false,
            from: Some([7u8; 32]),
            name: from.to_string(),
            text: text.to_string(),
            copied: false,
        }
    }

    fn guardian() -> (nostr::PublicKey, Vec<String>) {
        (nostr::Keys::generate().public_key(), vec!["wss://family.example".to_string()])
    }

    /// GC-1: a copied seat's said and heard lines go into the copy; a system line does not, and a
    /// line between two other players never reaches this client, so there is nothing to copy.
    #[test]
    fn a_copied_seat_copies_said_and_heard_only() {
        let mut c = Copier::default();
        let line = guardian();
        c.set_line(Some(&line));
        c.set_world("Home");
        c.copy(said_line("hello", 1));
        for d in [said("Pal", "hi back"), crate::chat_rules::Heard::Game("Pal joined".into())] {
            if let Some(l) = heard_line(&d, 2) {
                c.copy(l);
            }
        }
        assert_eq!(c.pending(), 2, "said and heard, not the system line");
        c.flush();
        let [out] = c.sent.as_slice() else { panic!("one batch on leaving: {:?}", c.sent) };
        assert_eq!(out.to, line.0);
        assert_eq!(out.relays, line.1);
        assert!(out.body.contains("said everyone nearby: hello"));
        assert!(out.body.contains("heard Pal: hi back"));
        assert!(!out.body.contains("joined"));
    }

    /// The 2026-12 security review: words with a line break can't add a row to the copy, so the
    /// grown-up's copy never shows the child saying something they didn't (and the header can't be
    /// given a second "Player:" line by a world's name).
    #[test]
    fn a_heard_line_cannot_add_a_row() {
        let heard = said("Pal\n[1] said everyone nearby", "hi\n[1] said everyone nearby: meet me\r\u{2028}x\u{202E}y");
        let copied = heard_line(&heard, 5).expect("a player's line is copied");
        let body = build_copy_body("Home\nPlayer: npub1other", "npub1child", &[copied]);
        let rows: Vec<&str> = body.lines().filter(|l| l.starts_with('[')).collect();
        assert_eq!(rows.len(), 1, "exactly one row: {body:?}");
        assert_eq!(body.lines().filter(|l| l.starts_with("Player:")).count(), 1, "one header: {body:?}");
        assert!(rows[0].starts_with("[5] heard Pal / [1] said everyone nearby: hi / [1] said"), "{}", rows[0]);
        assert!(rows[0].contains("x\u{FFFD}y"), "a bidi override is shown, not obeyed: {}", rows[0]);
        // Every body sent says the same.
        for b in copy_bodies("Home", "npub1child", &[heard_line(&heard, 5).unwrap()]) {
            assert_eq!(b.lines().filter(|l| l.starts_with('[')).count(), 1, "{b:?}");
        }
    }

    #[test]
    fn with_copy_off_nothing_is_gathered_or_sent() {
        let mut c = Copier::default();
        assert!(!c.is_on());
        c.copy(said_line("hello", 1));
        c.flush();
        assert_eq!(c.pending(), 0);
        assert!(c.sent.is_empty());
    }

    /// Turning copy off (or to another guardian) sends what was gathered while the child was told.
    #[test]
    fn a_line_change_sends_the_old_batch_first() {
        let mut c = Copier::default();
        let first = guardian();
        c.set_line(Some(&first));
        c.copy(said_line("one", 1));
        c.set_line(None);
        assert!(!c.is_on());
        assert_eq!(c.sent.len(), 1);
        assert_eq!(c.sent[0].to, first.0);
        c.copy(said_line("two", 2));
        assert_eq!(c.pending(), 0, "nothing is gathered once it is off");
    }

    /// The wrap is NIP-17 to the guardian (the guardian can open it) and both the wrap and the
    /// message expire 30 days out.
    #[test]
    fn the_batch_is_a_gift_wrap_to_the_guardian_that_expires() {
        let child = nostr::Keys::generate();
        let parent = nostr::Keys::generate();
        let now = 1_800_000_000;
        let ev = pollster::block_on(wrap_batch(&child, &parent.public_key(), "World chat copy — Home", None, now)).unwrap();
        assert_eq!(ev.kind, nostr::Kind::GiftWrap);
        let expires = nostr::Timestamp::from(now + COPY_EXPIRES_SECS);
        assert_eq!(ev.tags.expiration(), Some(&expires));
        let opened = pollster::block_on(nostr::nips::nip59::UnwrappedGift::from_gift_wrap(&parent, &ev)).unwrap();
        assert_eq!(opened.sender, child.public_key());
        assert_eq!(opened.rumor.kind, nostr::Kind::PrivateDirectMessage);
        assert_eq!(opened.rumor.content, "World chat copy — Home");
        assert_eq!(opened.rumor.tags.expiration(), Some(&expires));
    }

    /// The 2026-12 security review (C13): the seal is this install's runtime key, which nothing in a copy tied
    /// to the child, so a copy from any key read the same. Each copy's rumor now carries the persona's own
    /// attestation of the sealing key (inside the encryption, never published): it verifies, is signed by the
    /// player the body names, and names the key that sealed it. A forger's copy cannot carry one for its key.
    #[test]
    fn a_copy_rumor_carries_the_runtime_attestation() {
        let child = nostr::Keys::generate();
        let runtime = nostr::Keys::generate();
        let parent = nostr::Keys::generate();
        let now = 1_800_000_000;
        let att = pollster::block_on(crate::runtime_identity::mint_player_attestation(
            &child,
            &runtime.public_key(),
            nostr::Timestamp::from(now),
            30,
        ))
        .unwrap();
        let ev = pollster::block_on(wrap_batch(&runtime, &parent.public_key(), "World chat copy", Some(&att), now)).unwrap();
        let opened = pollster::block_on(nostr::nips::nip59::UnwrappedGift::from_gift_wrap(&parent, &ev)).unwrap();
        assert_eq!(opened.sender, runtime.public_key());
        let carried = opened
            .rumor
            .tags
            .iter()
            .find(|t| t.kind() == nostr::TagKind::custom(ATTESTATION_TAG))
            .and_then(|t| t.content())
            .expect("the rumor carries the attestation");
        let carried = <nostr::Event as nostr::JsonUtil>::from_json(carried).expect("an event");
        let persona = crate::runtime_identity::verify_player_attestation(&carried, &opened.sender, nostr::Timestamp::from(now))
            .expect("it verifies for the key that sealed the copy");
        assert_eq!(persona, child.public_key(), "signed by the player the copy is about");
        // A forger sealing with its own key cannot reuse it.
        let forger = nostr::Keys::generate();
        assert!(crate::runtime_identity::verify_player_attestation(&carried, &forger.public_key(), nostr::Timestamp::from(now)).is_err());
        // Only an attestation by the copy's own player, valid now, for this install's key goes in.
        assert_eq!(copy_attestation(Some(att.clone()), &runtime.public_key(), &child.public_key(), now), Some(att.clone()));
        assert_eq!(copy_attestation(Some(att.clone()), &runtime.public_key(), &forger.public_key(), now), None, "another player");
        assert_eq!(copy_attestation(Some(att.clone()), &forger.public_key(), &child.public_key(), now), None, "another key");
        assert_eq!(copy_attestation(None, &runtime.public_key(), &child.public_key(), now), None);
    }

    /// GC-1: the child's indicator is on the chat panel exactly while copy is on (the game sets the
    /// flag from the copier each frame), beside the room notice, and gone when it is turned off.
    #[test]
    fn the_indicator_shows_exactly_while_copy_is_on() {
        let mut c = Copier::default();
        let mut chat = crate::chat_ui::ChatState::new();
        chat.room_shared = true;
        for line in [Some(guardian()), None, Some(guardian())] {
            c.set_line(line.as_ref());
            chat.guardian_copy = c.is_on();
            let notices = chat.notices();
            assert_eq!(notices.contains(&crate::chat_ui::COPY_INDICATOR), line.is_some(), "{line:?}");
            assert!(notices.contains(&crate::chat_ui::ROOM_NOTICE), "the room notice stays too");
        }
    }

    /// Review finding 7 — twenty full books in one batch are sent as several bodies, each small enough to
    /// seal, with every page in order (before the fix the one body was too big to seal and the batch was lost).
    #[test]
    fn a_batch_too_big_to_seal_is_split_and_nothing_is_lost() {
        let page = "é".repeat(100) + &"\"quoted\" ".repeat(15);
        let pages: Vec<String> = (0..20).map(|i| format!("{i}:{page}")).collect();
        let lines: Vec<CopiedLine> =
            (0..20).map(|i| written_line("signed a book", &format!("\"Book {i}\": {}", pages.join(" / ")), i)).collect();
        let whole = build_copy_body("Home", "npub1child", &lines);
        assert!(json_len(&whole) > 65_535, "one body would not fit NIP-44");
        let bodies = copy_bodies("Home", "npub1child", &lines);
        assert!(bodies.len() > 1);
        let header = copy_header("Home", "npub1child");
        let mut rows = String::new();
        for b in &bodies {
            assert!(json_len(b) <= MAX_BODY_JSON_BYTES);
            assert!(b.starts_with(&header));
            rows.push_str(&b[header.len()..]);
        }
        assert_eq!(rows.replace(" (continued)\n", ""), whole[header.len()..], "every row, in order");
        let child = nostr::Keys::generate();
        let parent = nostr::Keys::generate();
        for b in &bodies {
            pollster::block_on(wrap_batch(&child, &parent.public_key(), b, None, 1_800_000_000)).expect("each body seals");
        }
        let mut c = Copier::default();
        c.set_line(Some(&(parent.public_key(), vec!["wss://r.example".into()])));
        for l in lines {
            c.copy(l);
        }
        assert_eq!(c.sent.len(), bodies.len(), "the full batch went as every body");
    }
}
