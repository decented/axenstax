//! S10a G3b-2 tests: the look-alike warning (decision 12). The rule's own tests come first; then one
//! test per surface decision 12 names, each through that surface's real draw or model code, and
//! `a_look_alike_name_is_called_out`, which asks every surface the same question.

use nostr::{Keys, ToBech32};

use super::*;
use crate::comms::Tier;
use crate::contacts::{AddedVia, Contact, Scope};

fn key() -> Key {
    Keys::generate().public_key().to_bytes()
}

fn npub_of(k: &Key) -> String {
    nostr::PublicKey::from_slice(k).unwrap().to_bech32().unwrap()
}

fn contact(pubkey: Key, name: Option<&str>, tier: Tier) -> Contact {
    Contact {
        pubkey,
        display_name: name.map(str::to_string),
        tier,
        scope: Scope::Own,
        runtime_pubkey: None,
        added_via: AddedVia::Paste,
        added_at: 0,
        last_joined: None,
    }
}

/// The player knows Sam; somebody else is called "Sаm" (a Cyrillic "а").
const SAM: &str = "Sam";
const LOOK_ALIKE: &str = "S\u{0430}m";

struct People {
    sam: Key,
    other: Key,
}

fn people() -> People {
    People { sam: key(), other: key() }
}

impl People {
    fn known(&self) -> Known {
        let mut k = Known::default();
        k.add(self.sam, SAM);
        k
    }
    /// What every surface must say about `other` shown as "Sаm".
    fn warning(&self) -> String {
        sentence(SAM, &self.other)
    }
}

// ─── The rule ───────────────────────────────────────────────────────────────

#[test]
fn a_name_that_reads_the_same_under_another_key_is_a_look_alike() {
    let p = people();
    let known = p.known();
    for shown in [
        "Sam",
        "sam",
        "SAM",
        "S a m",
        "S.a.m",
        LOOK_ALIKE,
        "\u{FF33}\u{FF41}\u{FF4D}",
        "Sa\u{200B}m",
        "5am",
        "Sarn",
        "Sam-ab12",
        "Sam (guest)",
        "Sam-ab12 (guest)",
    ] {
        assert!(known.clash(shown, &p.other).is_some(), "{shown:?} should look like Sam");
    }
    let note = note(&known, LOOK_ALIKE, &p.other).unwrap();
    assert_eq!(note, p.warning());
    assert!(note.starts_with("A different person from the Sam you know ("), "{note}");
    assert!(note.contains(&short_key(&p.other)), "the short key rides with the warning: {note}");
    assert!(short_key(&p.other).starts_with("npub1") && short_key(&p.other).contains('\u{2026}'));
}

#[test]
fn the_same_key_or_a_different_name_is_never_called_out() {
    let p = people();
    let known = p.known();
    assert!(known.clash("Sam", &p.sam).is_none(), "the same person under the same key");
    assert!(known.clash(LOOK_ALIKE, &p.sam).is_none(), "the same key never warns, whatever the name");
    for shown in ["Samuel", "Sami", "Rowan", "Sam Smith", "Sa", "", "   ", "\u{2014}\u{2014}", "npub1abc"] {
        assert!(known.clash(shown, &p.other).is_none(), "{shown:?} is not Sam");
    }
    // A known name with nothing a person could read is never added.
    let mut k = Known::default();
    k.add(p.sam, "\u{2014}\u{2014}");
    k.add(p.sam, "   ");
    assert!(k.is_empty());
    assert!(k.clash("\u{2014}", &p.other).is_none());
}

#[test]
fn the_names_come_from_the_contacts_that_have_one() {
    let p = people();
    let book = vec![contact(p.sam, Some(SAM), Tier::Kin), contact(key(), None, Tier::Kith), contact(key(), Some("  "), Tier::Kith)];
    let known = Known::from_book(&book);
    assert_eq!(known.name_of(&p.sam), Some(SAM));
    assert!(known.clash(LOOK_ALIKE, &p.other).is_some());
    assert_eq!(Known::from_book(&[]), Known::default());
}

#[test]
fn a_roster_npub_names_its_key() {
    let p = people();
    let known = p.known();
    assert_eq!(key_of_npub(&npub_of(&p.other)), Some(p.other));
    assert_eq!(key_of_npub(""), None, "a guest has no npub");
    assert_eq!(key_of_npub("npub1notakey"), None);
    assert_eq!(key_of_npub(&hex::encode(p.other)), None, "never hex");
    assert_eq!(note_for_npub(&known, LOOK_ALIKE, &npub_of(&p.other)), Some(p.warning()));
    assert_eq!(note_for_npub(&known, LOOK_ALIKE, ""), None);
    assert_eq!(note_for_npub(&known, LOOK_ALIKE, &npub_of(&p.sam)), None);
}

#[test]
fn the_warning_carries_no_money_or_social_words() {
    let p = people();
    let text = format!("{} {}", p.warning(), with_note("Sam", Some(&p.warning())));
    let money = crate::copy_lint::banned_in(&text, crate::copy_lint::BANNED_MONEY_WORDS);
    assert!(money.is_empty(), "money words in the look-alike line: {money:?}");
}

// ─── The surfaces ───────────────────────────────────────────────────────────

/// Every piece of text a frame painted.
fn painted(output: &egui::FullOutput) -> Vec<String> {
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
        match shape {
            egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    output.shapes.iter().for_each(|clipped| walk(&clipped.shape, &mut out));
    out
}

fn input() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))),
        ..Default::default()
    }
}

/// Run `draw` for a few frames (a window and a card need more than one to appear) and collect the
/// text of the last.
fn frames(ctx: &egui::Context, mut draw: impl FnMut(&egui::Context)) -> Vec<String> {
    let mut last = Vec::new();
    for _ in 0..4 {
        last = painted(&ctx.run(input(), |ctx| draw(ctx)));
    }
    last
}

fn says(text: &[String], want: &str) -> bool {
    text.iter().any(|t| t.contains(want))
}

/// The lobby's Friends column, drawn by its real code, for a book.
fn friends_column(book: Vec<Contact>) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut state = crate::menu::MenuState::new();
    state.contacts = book;
    frames(&ctx, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let m = crate::ui_safe_area::Metrics::of(ctx);
            let _ = crate::friends_ui::draw_friends_section(ui, &mut state, &m);
        });
    })
}

/// The in-world player inspector, opened, for a roster.
fn inspector(known: &Known, handle: &str, npub: &str) -> Vec<String> {
    let ctx = egui::Context::default();
    // The inspector starts collapsed to its title bar: open it, as a player's click would.
    let mut open = egui::collapsing_header::CollapsingState::load_with_default_open(
        &ctx,
        egui::Id::new("player_inspect").with("collapsing"),
        false,
    );
    open.set_open(true);
    open.store(&ctx);
    let mut roster = std::collections::HashMap::new();
    roster.insert(1u32, crate::remote_client::RemoteIdentity { handle: handle.to_string(), npub: npub.to_string() });
    frames(&ctx, |ctx| crate::hud_ui::draw_player_inspect(ctx, &roster, &Default::default(), known, false))
}

/// The operator's Connected list.
fn operator_roster(known: &Known, handle: &str, npub: &str) -> Vec<String> {
    let ctx = egui::Context::default();
    let snap = crate::console_snapshot::ConsoleSnapshot {
        roster: vec![crate::console_snapshot::PlayerRow { npub: npub.to_string(), handle: handle.to_string(), connected_secs: 5 }],
        ..Default::default()
    };
    frames(&ctx, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| crate::operator_panel::draw_operator_panel(ui, &snap, known));
    })
}

/// A delivered line, as the game loop turns it into a chat line for a screen whose contacts are `book`.
fn delivered(book: Vec<Contact>, from: Key, name: &str, kind: crate::protocol::ChatWireKind) -> String {
    let mut rig = crate::admin::test_rig::Rig::new("g3b2-chat");
    let me = Keys::generate().public_key();
    let screen = crate::chat_rules::Screen { owner: Some(me), seats: 1 };
    let hearing = crate::chat_rules::Hearing::of(rig.store.household(), &screen, book, None, crate::admin::test_rig::now());
    // The line as a screen that hears this speaker shows it (`Hearing::heard`'s `Said`).
    let room = kind == crate::protocol::ChatWireKind::Room;
    let heard = crate::chat_rules::Heard::Said { room, from: Some(from), name: name.to_string(), text: "hello".to_string(), copied: false };
    let warning = hearing.look_alike(Some(from), name);
    crate::GameState::chat_line_for_delivery(&heard, 0, warning.as_deref()).text
}

/// Tab completion for `/who `, where `who` offers the roster, drawn by the real chat overlay.
fn completion_list(notes: &[(String, String)], roster: &[String]) -> Vec<String> {
    use crate::commands::registry::Command;
    struct Who;
    impl Command for Who {
        fn name(&self) -> &'static str {
            "who"
        }
        fn help(&self) -> &'static str {
            "test"
        }
        fn usage(&self) -> &'static str {
            "/who <player>"
        }
        fn execute(&self, _ctx: &mut crate::commands::CommandContext, _args: &[String]) -> crate::commands::CommandResult {
            crate::commands::CommandResult::Silent
        }
        fn complete(&self, _before: &[&str], partial: &str, ctx: &crate::commands::CompletionContext) -> Vec<String> {
            crate::commands::complete::matching(ctx.roster_names, partial)
        }
    }
    let mut registry = crate::commands::CommandRegistry::new();
    registry.register(Box::new(Who));
    let comp = crate::commands::CompletionContext {
        op_level: crate::commands::OpLevel::Op,
        registry: &registry,
        roster_names: roster,
        roster_notes: notes,
    };
    let mut chat = crate::chat_ui::ChatState::new();
    chat.open_with_prefix("/who ");
    let ctx = egui::Context::default();
    frames(&ctx, |ctx| {
        let _ = crate::chat_ui::draw_chat(ctx, &mut chat, 0, 1.0, Some(&comp));
    })
}

#[test]
fn a_look_alike_name_is_called_out() {
    let p = people();
    let want = p.warning();
    let npub = npub_of(&p.other);
    let known = p.known();
    let book = vec![contact(p.sam, Some(SAM), Tier::Kin)];
    let mut with_other = book.clone();
    with_other.push(contact(p.other, Some(LOOK_ALIKE), Tier::Kith));

    // Friends column: both rows are named, and the look-alike's row carries the warning and its key.
    let text = friends_column(with_other.clone());
    assert!(says(&text, &want), "friends column: {text:?}");

    // Join toast.
    let toast = crate::friends_ui::joined_toast_for("Ivy's Hollow", LOOK_ALIKE, &p.other, &book);
    assert!(toast.contains(&want), "join toast: {toast}");

    // Admin page: an Ask (a persona asking to play here; the sign-in prompt shows the key instead, D-G4a-3
    // revised) and a limit set for a persona.
    let pk = nostr::PublicKey::from_slice(&p.other).unwrap();
    let mut names = known.clone();
    names.add(p.other, LOOK_ALIKE);
    let ask = crate::admin::Request::new("install", 0, crate::admin::Body::Approve { subject: pk, contact: None });
    let lines = crate::persona_gate::prompt_lines(&ask, &names);
    assert!(lines.iter().any(|l| l.contains(&want)), "approval prompt: {lines:?}");
    assert_eq!(lines[0], ask.sentence(), "what is shown to sign is untouched");
    let page = crate::admin::Request::new(
        "install",
        0,
        crate::admin::Body::Limits { subject: Some(pk), off: Default::default(), guests: None },
    );
    let lines = crate::persona_gate::prompt_lines(&page, &names);
    assert!(lines.iter().any(|l| l.contains(&want)), "admin page: {lines:?}");

    // In-world player inspector.
    let text = inspector(&known, LOOK_ALIKE, &npub);
    assert!(says(&text, &want), "in-world inspector: {text:?}");

    // Delivered chat (a player's line and the world room's).
    for kind in [crate::protocol::ChatWireKind::Player, crate::protocol::ChatWireKind::Room] {
        let line = delivered(book.clone(), p.other, LOOK_ALIKE, kind);
        assert!(line.contains(&want) && line.ends_with(": hello"), "delivered chat {kind:?}: {line}");
    }

    // Operator roster.
    let text = operator_roster(&known, LOOK_ALIKE, &npub);
    assert!(says(&text, &want), "operator roster: {text:?}");

    // Command completion.
    let text = completion_list(&[(LOOK_ALIKE.to_string(), want.clone())], &[LOOK_ALIKE.to_string()]);
    assert!(says(&text, &want), "command completion: {text:?}");
}

/// Added after R1: a revoke of a persona's grant (`Body::RevokeGrant`) names that persona, so its
/// prompt carries the look-alike line as any other named persona's does; a machine-wide one names
/// nobody.
#[test]
fn revoking_a_look_alikes_grant_is_called_out() {
    let p = people();
    let want = p.warning();
    let pk = nostr::PublicKey::from_slice(&p.other).unwrap();
    let mut names = p.known();
    names.add(p.other, LOOK_ALIKE);
    let record = nostr::EventId::all_zeros();
    let capability = crate::capability::Capability::LanPlay;
    let revoke = crate::admin::Request::new(
        "install",
        0,
        crate::admin::Body::RevokeGrant { record, subject: Some(pk), capability },
    );
    let lines = crate::persona_gate::prompt_lines(&revoke, &names);
    assert_eq!(lines[0], revoke.sentence(), "what is shown to sign is untouched");
    assert!(lines.iter().any(|l| l.contains(&want)), "revoke prompt: {lines:?}");
    let machine = crate::admin::Request::new(
        "install",
        0,
        crate::admin::Body::RevokeGrant { record, subject: None, capability },
    );
    assert_eq!(crate::persona_gate::prompt_lines(&machine, &names), vec![machine.sentence()]);
}

#[test]
fn no_surface_warns_about_a_name_that_is_not_a_look_alike() {
    let p = people();
    let known = p.known();
    let npub = npub_of(&p.other);
    let book = vec![contact(p.sam, Some(SAM), Tier::Kin), contact(p.other, Some("Rowan"), Tier::Kith)];
    let any = |text: &[String]| says(text, "A different person");

    assert!(!any(&friends_column(book.clone())), "friends column");
    assert!(!crate::friends_ui::joined_toast_for("Ivy's Hollow", "Rowan", &p.other, &book).contains("different person"));
    assert!(!any(&inspector(&known, "Rowan", &npub)), "inspector");
    assert!(!any(&inspector(&known, SAM, &npub_of(&p.sam))), "the same person under the same key");
    assert!(!any(&operator_roster(&known, "Rowan", &npub)), "operator roster");
    assert!(!delivered(book.clone(), p.other, "Rowan", crate::protocol::ChatWireKind::Player).contains("different person"));
    assert!(!delivered(book, p.sam, SAM, crate::protocol::ChatWireKind::Player).contains("different person"), "the real Sam");
    assert!(!any(&completion_list(&[], &["Rowan".to_string()])), "completion");
    let pk = nostr::PublicKey::from_slice(&p.other).unwrap();
    let mut names = known;
    names.add(p.other, "Rowan");
    let ask = crate::admin::Request::new("install", 0, crate::admin::Body::Approve { subject: pk, contact: None });
    assert_eq!(crate::persona_gate::prompt_lines(&ask, &names), vec![ask.sentence()]);
}

#[test]
fn a_look_alike_in_the_online_panels_connected_list_is_called_out() {
    let p = people();
    let book = vec![contact(p.sam, Some(SAM), Tier::Kin), contact(p.other, Some(LOOK_ALIKE), Tier::Kith)];
    let label = crate::friends_ui::connected_label("whatever", Some(&p.other), &book);
    assert!(label.contains(&p.warning()), "{label}");
    let plain = crate::friends_ui::connected_label("whatever", Some(&p.sam), &[contact(p.sam, Some(SAM), Tier::Kin)]);
    assert_eq!(plain, "Sam");
}

/// D-G4a-3 (revised): the sign-in prompt for a refused persona shows the key it asks with, short and
/// in full to copy (an `npub`, never hex), and tells the player to check it with the person. It
/// carries no look-alike line (the refused persona has no name to compare).
#[test]
fn the_sign_in_prompt_shows_the_asking_key_in_full_and_says_to_check_it() {
    let subject = nostr::Keys::generate().public_key();
    let ask = crate::admin::Request::new("install", 0, crate::admin::Body::Approve { subject, contact: None });
    let full = nostr::ToBech32::to_bech32(&subject).unwrap();
    let drawn = |request: &crate::admin::Request| {
        let ctx = egui::Context::default();
        let mut last = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))),
                ..Default::default()
            };
            last = painted(&ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| crate::admin_ui::draw_asking_key(ui, request));
            }));
        }
        last
    };

    let text = drawn(&ask);
    assert!(text.iter().any(|t| t.contains(&full)), "the full npub is shown to copy: {text:?}");
    assert!(text.iter().any(|t| t.contains(&crate::admin::short_key(&subject))), "and its short form: {text:?}");
    assert!(text.iter().any(|t| t.contains(crate::persona_gate::CHECK_THIS_KEY)), "and the line to check it: {text:?}");
    assert!(
        text.iter().all(|t| !t.contains(&subject.to_hex()) && !t.contains("different person")),
        "never hex, and no look-alike line on this surface: {text:?}"
    );
    assert!(crate::copy_lint::banned_in(crate::persona_gate::CHECK_THIS_KEY, crate::copy_lint::BANNED_MONEY_WORDS).is_empty());

    // Only a player's Ask has a key to show.
    let claim = crate::admin::Request::new("install", 0, crate::admin::Body::AdminClaim { ask_each_time: false });
    assert!(crate::persona_gate::asking_key(&claim).is_none());
    assert!(drawn(&claim).is_empty(), "nothing is drawn for a request that is not an Ask");
}
