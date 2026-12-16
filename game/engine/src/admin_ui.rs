//! Tier 3 S10a (G4a): the grown-ups page, opened from Settings (build plan S10 decisions 1, 2, 5
//! to 7, 10, 12, 13; spec §7.3 to §7.5, §7.8). The rules live in `admin_page.rs`; this file draws
//! them, and holds the page's copy (so `copy_lint` reads every line of it).
//!
//! Every change is shown first, with who signs, what, how long and the check words, and is signed
//! on the grown-up's phone only after "Sign on my phone". The page names no file, path or step
//! for resetting the admin: recovery is the one line [`admin::RECOVERY_TEXT`].
//!
//! Native only.
#![cfg(not(target_arch = "wasm32"))]

use nostr::PublicKey;

use crate::admin::{self, Body, Household, Source};
use crate::admin_page::{self, AdminPage, Note, Pairing, Shown};
use crate::capability::{self, GrantScope, GuestLevel, Limit};
use crate::look_alike::Known;

pub const HEADING: &str = "Grown-ups";
pub const OPEN: &str = "Open the grown-ups page";
pub const SETTINGS_LEAD: &str = "Controls for the grown-up who looks after this computer.";
pub const LEAD: &str = "Controls for the grown-up who looks after this computer. Each change is signed on that \
                        grown-up's phone, over a pairing of its own that never signs anyone in.";
pub const PAIR_LEAD: &str = "Pair the signer of the grown-up who looks after this computer.";
pub const PAIR_BUTTON: &str = "Pair by QR code";
pub const SCAN: &str = "Scan this with Signet on the grown-up's phone, then approve. It shows as \"Axe'n'Stax permissions\".";
pub const CHECKING: &str = "Checking the pairing with the grown-up's phone…";
pub const PAIR_FAILED: &str = "The pairing didn't complete";
pub const DISCONNECT: &str = "Disconnect this pairing";
pub const DISCONNECT_NOTE: &str = "Disconnecting stops new changes only. To withdraw one, use Revoke.";
/// The spec's advice, word for word (§7.3).
pub const ALWAYS_ADVICE: &str = "If you set your signer to always allow this one, every request made on this machine is \
                                 approved without asking you. Choose 'ask me each time' unless you are the only person \
                                 who uses it.";
pub const CLAIM_QUESTION: &str = "Who looks after this copy of the game?";
pub const I_DO: &str = "I do";
pub const NOT_NOW: &str = "Not now";
pub const ASK_EACH_TIME: &str = "Ask on my phone each time I play here";
pub const NOT_AN_ADMIN: &str = "The signer paired here isn't an admin of this computer.";
pub const UNREADABLE: &str = "The game can't read this computer's admin records, so everyone is held to the tightest \
                              settings until they can be read again.";
pub const WHOLE_COMPUTER: &str = "The admins of this computer are set for the whole computer, so they can't be changed here.";
pub const ADMINS: &str = "Admins";
pub const ADD_ADMIN: &str = "Add an admin (their npub)";
pub const ADD: &str = "Add";
pub const REMOVE: &str = "Remove";
pub const REVOKE: &str = "Revoke";
pub const ASKS_EACH_TIME: &str = "asks on their phone each time";
pub const WAITING: &str = "Waiting for a yes";
pub const REVIEW: &str = "Review";
pub const PLAYER: &str = "A player on this computer (their npub)";
pub const MAY_PLAY_HERE: &str = "May play here";
pub const SAY_YES: &str = "Say yes";
pub const FRIEND: &str = "A friend they may play with (their npub)";
pub const SAY_YES_TO_FRIEND: &str = "Say yes to this friend";
pub const PERMISSIONS: &str = "Permissions (each is its own line, off until you turn it on)";
pub const TURN_ON: &str = "Turn on:";
/// The two ways a grant is offered (D-G4a-1).
pub const ONCE: &str = "Once (until the game closes)";
pub const ALWAYS: &str = "Always";
pub const IS_ON: &str = "on";
/// Guardian copy (GC-1): the per-player box. Ticked means this player's own chat (what they say and
/// what is said to them) is copied to the admin signing, and they always see that it is.
pub const COPY_CHAT_TO_ME: &str = "Copy this player's chat to me";
pub const COPY_CHAT_ELSEWHERE: &str = "Their chat is copied to another grown-up.";
/// Under a ticked copy box: the key the copies are sent from, so the grown-up can check a copy's
/// sender in their reader (the 2026-12 security review).
pub fn copies_come_from(short_npub: &str) -> String {
    format!("Copies are sent from this computer's key, {short_npub}.")
}
pub const NO_COPY_RELAYS: &str =
    "Add a wss:// relay of your own to Your relays first: the copy goes there, sealed to you.";
pub const LIMITS: &str = "Limits (ticked means turned off)";
pub const EVERYONE: &str = "Everyone on this computer";
pub const SWITCH: &str = "New contacts need my yes";
pub const GUESTS: &str = "Guests";
pub const YESES: &str = "Who has a yes";
pub const GRANTED: &str = "Turned on";
pub const NONE_YET: &str = "None yet.";
pub const CONFIRM_HEADING: &str = "Check this before you sign";
pub const SIGNED_BY: &str = "Signed by";
pub const HOW_LONG: &str = "How long";
pub const UNTIL_WITHDRAWN: &str = "until you withdraw it";
pub const UNTIL_CLOSED: &str = "until the game closes";
pub const WITHDRAWS: &str = "This withdraws";
pub const CHECK_WORDS: &str = "Check words";
pub const CONFIRM_ADVICE: &str = "Your signer should show the same four words. If it shows different words, or you \
                                  can't see this screen, say no on your phone.";
pub const SIGN: &str = "Sign on my phone";
pub const CANCEL: &str = "Cancel";
pub const SAY_NO: &str = "Say no";
pub const PAIR_FIRST: &str = "Pair the grown-up's signer first.";
pub const SIGNING: &str = "Approve it in Signet on your phone…";
pub const SAVED: &str = "Signed and saved.";
pub const BAD_KEY: &str = "That isn't an npub.";
pub const CLEAR_CARRIED: &str = "Clear the old Signet blocks";
pub const CLEARED: &str = "The old Signet blocks are cleared.";
pub const BACK: &str = "Back";
/// What the page says plainly about what it cannot do yet (no join proof). Shown only where the
/// computer has an admin (R3): what it says about a pinned server is D-G3a-3.
pub const NO_HOST_PROOF: &str = "No join yet proves who is hosting a world. A friend's world and an invite are checked \
                                 against the player's contacts. A server whose address carries its operator's key is \
                                 checked against them only for a player who isn't an admin; for an admin it only has \
                                 to prove it belongs to that operator.";
pub const CHILD_REFUSED: &str = "On this computer, a player who isn't an admin can't join by room code, by a server \
                                 address alone or by a Keep link, because the game can't yet check who is hosting \
                                 those. They play with a friend once you say yes to that friend (unless \"New contacts \
                                 need my yes\" is off), and games on this network stay off until \"play with other \
                                 machines on the local network\" is turned on.";

const AMBER: egui::Color32 = egui::Color32::from_rgb(230, 200, 150);
const GOOD: egui::Color32 = egui::Color32::from_rgb(150, 220, 150);
const DIM: egui::Color32 = egui::Color32::from_rgb(150, 150, 160);

/// The line for what last happened.
pub fn note_line(note: &Note) -> String {
    use crate::admin::RecordError as E;
    match note {
        Note::Saved => SAVED.to_string(),
        Note::BadKey => BAD_KEY.to_string(),
        Note::NoCopyRelays => NO_COPY_RELAYS.to_string(),
        Note::Cleared => CLEARED.to_string(),
        Note::SignerFailed(e) => format!("It wasn't signed: {e}"),
        Note::ClearRefused(crate::persona_store::ClearRefused::Io(why)) => {
            format!("Not cleared. It couldn't be saved: {why}")
        }
        Note::ClearRefused(_) => format!("Not cleared. {NOT_AN_ADMIN}"),
        Note::ClearPending(why) => format!(
            "Signed and saved, but the old Signet blocks couldn't be cleared: {why}. They are cleared \
             the next time this page is opened after the game restarts."
        ),
        Note::Refused(e) => match e {
            E::NotAnAdmin => NOT_AN_ADMIN.to_string(),
            E::NotFromZeroAdmins => "This computer already has an admin.".to_string(),
            E::CannotRemove => "The last admin can't be removed here.".to_string(),
            E::Unreadable => UNREADABLE.to_string(),
            E::LockedForTheComputer => WHOLE_COMPUTER.to_string(),
            E::Duplicate => "That change is already saved.".to_string(),
            E::SettingsChanged => "Another grown-up changed these settings. Check them again.".to_string(),
            E::Io(why) => format!("It couldn't be saved: {why}"),
            _ => "That record didn't match the one shown, so it wasn't kept.".to_string(),
        },
    }
}

/// A persona as the page names it: its name from the contacts you have (if any) and its short key,
/// and the look-alike warning when that name looks like another you know.
fn who(pk: &PublicKey, known: &Known) -> (String, Option<String>) {
    let key = pk.to_bytes();
    match known.name_of(&key) {
        Some(name) => (format!("{name} ({})", admin::short_key(pk)), crate::look_alike::note(known, name, &key)),
        None => (admin::short_key(pk), None),
    }
}

fn who_label(ui: &mut egui::Ui, pk: &PublicKey, known: &Known) {
    let (name, note) = who(pk, known);
    ui.label(name);
    if let Some(note) = note {
        ui.colored_label(AMBER, note);
    }
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(egui::RichText::new(text).strong());
}

/// D-G4a-2 (spec §7.3): the claim question, asked once at the first sign-in on a computer with
/// no admin.
pub const CLAIM_PROMPT: &str = "Set up grown-up controls on this computer?";
pub const SET_UP: &str = "Set up";

/// The claim question in a small window over the lobby (the lobby stays usable behind it).
/// `Some(true)`: "Set up"; `Some(false)`: "Not now"; `None`: not answered yet.
pub fn draw_claim_question(ctx: &egui::Context) -> Option<bool> {
    let mut answer = None;
    egui::Window::new(HEADING)
        .id(egui::Id::new("claim_question"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| answer = claim_question_body(ui));
    answer
}

/// The question's body, as [`draw_claim_question`] draws it.
pub fn claim_question_body(ui: &mut egui::Ui) -> Option<bool> {
    let mut answer = None;
    ui.label(CLAIM_PROMPT);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button(SET_UP).clicked() {
            answer = Some(true);
        }
        if ui.button(NOT_NOW).clicked() {
            answer = Some(false);
        }
    });
    answer
}

/// The page, in its own window (it replaces Settings while it is open). Returns false when the
/// player presses Back.
pub fn draw_window(ctx: &egui::Context, page: &mut AdminPage, known: &Known, relays: &[String], now: u64) -> bool {
    let mut open = true;
    let area = crate::ui_safe_area::rect(ctx);
    egui::Window::new(HEADING)
        .id(egui::Id::new("grown_ups_page"))
        .collapsible(false)
        .resizable(false)
        .max_width(area.width().min(560.0) - 24.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height((area.height() - 140.0).max(200.0))
                .auto_shrink([false, true])
                .show(ui, |ui| draw(ui, page, known, relays, now));
            ui.add_space(8.0);
            if ui.button(BACK).clicked() {
                open = false;
            }
        });
    open
}

/// The page's body.
pub fn draw(ui: &mut egui::Ui, page: &mut AdminPage, known: &Known, relays: &[String], now: u64) {
    page.tick(now);
    page.check_pairing();
    let h = page.household();
    ui.label(LEAD);
    if let Some(note) = page.note() {
        let colour = if matches!(note, Note::Saved | Note::Cleared) { GOOD } else { AMBER };
        ui.colored_label(colour, note_line(note));
    }
    if let Some(shown) = page.shown().cloned() {
        draw_confirm(ui, page, &shown, known);
        return;
    }
    if page.signing().is_some() {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(SIGNING);
        });
        ui.ctx().request_repaint();
        return;
    }

    draw_pairing(ui, page, relays);
    if h.restricted() {
        ui.add_space(8.0);
        ui.colored_label(AMBER, UNREADABLE);
        footer(ui, h.has_admin());
        return;
    }
    let me = page.paired_admin();
    let acting = me.filter(|pk| h.is_admin(pk));
    if !h.has_admin() {
        if !page.form.claim_dismissed {
            heading(ui, CLAIM_QUESTION);
            ui.checkbox(&mut page.form.claim_asks, ASK_EACH_TIME);
            ui.horizontal(|ui| {
                if ui.button(I_DO).clicked() {
                    page.i_do(relays, now);
                }
                if ui.button(NOT_NOW).clicked() {
                    page.form.claim_dismissed = true;
                }
            });
        }
    } else if me.is_some() && acting.is_none() {
        ui.add_space(6.0);
        ui.colored_label(AMBER, NOT_AN_ADMIN);
    }

    draw_waiting(ui, page, known, acting.is_some());
    draw_carried(ui, page, acting.is_some());
    if let Some(admin) = acting {
        draw_admins(ui, page, &h, admin, known, now);
        draw_player(ui, page, &h, known, admin, relays, now);
        draw_everyone(ui, page, &h, now);
        draw_in_force(ui, page, &h, known, now);
    }
    footer(ui, h.has_admin());
}

/// What the page cannot yet do, and how to recover. It describes the rules of an administered
/// computer, so a computer with no admin has none (R3).
fn footer(ui: &mut egui::Ui, administered: bool) {
    if !administered {
        return;
    }
    ui.add_space(12.0);
    ui.separator();
    for line in [NO_HOST_PROOF, CHILD_REFUSED, admin::RECOVERY_TEXT] {
        ui.label(egui::RichText::new(line).size(11.0).color(DIM));
        ui.add_space(4.0);
    }
}

fn draw_pairing(ui: &mut egui::Ui, page: &mut AdminPage, relays: &[String]) {
    ui.add_space(8.0);
    match page.pairing().clone() {
        Pairing::NotPaired => {
            ui.label(PAIR_LEAD);
            if ui.button(PAIR_BUTTON).clicked() {
                page.pair_by_qr(relays);
            }
        }
        Pairing::Checking => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(CHECKING);
            });
            ui.ctx().request_repaint();
        }
        Pairing::AwaitingScan { uri } => {
            ui.label(SCAN);
            ui.vertical_centered(|ui| crate::menu::draw_qr(ui, &uri, 260.0));
            if ui.button(CANCEL).clicked() {
                page.disconnect();
            }
            ui.ctx().request_repaint();
        }
        Pairing::Paired { admin } => {
            ui.label(format!("Paired: {}", admin::short_key(&admin)));
            if ui.button(DISCONNECT).clicked() {
                page.disconnect();
            }
            ui.label(egui::RichText::new(DISCONNECT_NOTE).size(11.0).color(DIM));
        }
        Pairing::Failed { message } => {
            ui.colored_label(AMBER, format!("{PAIR_FAILED}: {message}"));
            if ui.button(PAIR_BUTTON).clicked() {
                page.pair_by_qr(relays);
            }
        }
    }
    ui.label(egui::RichText::new(ALWAYS_ADVICE).size(11.0).color(DIM));
}

/// The asking persona's key on the sign-in prompt (D-G4a-3, revised): the short form, the full `npub`
/// to copy, and the line telling the player to check it. Nothing is drawn for a request that is not a
/// player's Ask.
pub fn draw_asking_key(ui: &mut egui::Ui, request: &admin::Request) {
    let Some((short, full)) = crate::persona_gate::asking_key(request) else { return };
    ui.label(format!("Key: {short}"));
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(&full).monospace().size(11.0));
        if ui.small_button("Copy").clicked() {
            ui.ctx().copy_text(full.clone());
        }
    });
    ui.colored_label(AMBER, crate::persona_gate::CHECK_THIS_KEY);
}

/// The confirmation step: everything the record says, then Sign or Cancel.
fn draw_confirm(ui: &mut egui::Ui, page: &mut AdminPage, shown: &Shown, known: &Known) {
    let req = &shown.request;
    heading(ui, CONFIRM_HEADING);
    let lines = crate::persona_gate::prompt_lines(req, known);
    for (i, line) in lines.iter().enumerate() {
        if i == 0 {
            ui.label(egui::RichText::new(line).strong());
        } else {
            ui.colored_label(AMBER, line);
        }
    }
    if let Some(about) = &shown.about {
        ui.label(format!("{WITHDRAWS}: {about}"));
    }
    match &req.body {
        Body::Grant { scope, .. } => {
            let how = if *scope == GrantScope::Once { UNTIL_CLOSED } else { UNTIL_WITHDRAWN };
            ui.label(format!("{HOW_LONG}: {how}"));
        }
        Body::Approve { .. } => {
            ui.label(format!("{HOW_LONG}: {UNTIL_WITHDRAWN}"));
        }
        Body::AdminClaim { ask_each_time } | Body::AdminAdd { ask_each_time, .. } => {
            ui.label(format!("{ASK_EACH_TIME}: {}", if *ask_each_time { "yes" } else { "no" }));
        }
        _ => {}
    }
    let signer = page.paired_admin();
    match &signer {
        Some(pk) => ui.label(format!("{SIGNED_BY}: {}", admin::short_key(pk))),
        None => ui.colored_label(AMBER, PAIR_FIRST),
    };
    ui.label(egui::RichText::new(format!("{CHECK_WORDS}: {}", req.check_phrase())).strong().size(16.0));
    ui.label(egui::RichText::new(CONFIRM_ADVICE).size(11.0).color(DIM));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.add_enabled(signer.is_some(), egui::Button::new(SIGN)).clicked() {
            page.confirm();
        }
        if ui.button(if shown.ask { SAY_NO } else { CANCEL }).clicked() {
            page.decline();
        }
    });
}

fn draw_waiting(ui: &mut egui::Ui, page: &mut AdminPage, known: &Known, acting: bool) {
    let Some(ask) = crate::persona_gate::pending_ask() else { return };
    heading(ui, WAITING);
    let lines = crate::persona_gate::prompt_lines(&ask, known);
    for (i, line) in lines.iter().enumerate() {
        if i == 0 {
            ui.label(line);
        } else {
            ui.colored_label(AMBER, line);
        }
    }
    if acting && ui.button(REVIEW).clicked() {
        page.show_ask(ask);
    }
}

fn draw_carried(ui: &mut egui::Ui, page: &mut AdminPage, acting: bool) {
    if !page.carried_unreadable() {
        return;
    }
    ui.add_space(8.0);
    ui.colored_label(AMBER, crate::signet_contacts::ui::CARRIED_UNREADABLE);
    if acting && ui.button(CLEAR_CARRIED).clicked() {
        page.clear_carried();
    }
}

fn draw_admins(ui: &mut egui::Ui, page: &mut AdminPage, h: &Household, me: PublicKey, known: &Known, now: u64) {
    heading(ui, ADMINS);
    let editable = h.source() != Source::System;
    if !editable {
        ui.label(WHOLE_COMPUTER);
    }
    let admins: Vec<PublicKey> = h.membership().admins().copied().collect();
    let last = admins.len() <= 1;
    for pk in admins {
        ui.horizontal_wrapped(|ui| {
            who_label(ui, &pk, known);
            let asks = h.membership().asks_each_time(&pk);
            if asks {
                ui.label(egui::RichText::new(ASKS_EACH_TIME).color(DIM));
            }
            if editable && !last && ui.button(REMOVE).clicked() {
                page.show(Body::AdminRemove { subject: pk }, now);
            }
        });
    }
    if !editable {
        return;
    }
    let mut asks = h.membership().asks_each_time(&me);
    if ui.checkbox(&mut asks, ASK_EACH_TIME).changed() {
        page.show(Body::AdminAdd { subject: me, ask_each_time: asks }, now);
    }
    ui.label(ADD_ADMIN);
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut page.form.add_npub);
        if ui.button(ADD).clicked() {
            match admin_page::parse_key(&page.form.add_npub) {
                Some(subject) => {
                    let ask_each_time = page.form.add_asks;
                    page.show(Body::AdminAdd { subject, ask_each_time }, now);
                }
                None => page.set_note(Note::BadKey),
            }
        }
    });
    ui.checkbox(&mut page.form.add_asks, ASK_EACH_TIME);
}

fn limit_boxes(ui: &mut egui::Ui, page: &mut AdminPage, h: &Household, subject: Option<PublicKey>, now: u64) {
    let off = capability::own_limits(h, subject.as_ref());
    for limit in Limit::ALL {
        let mut ticked = off.contains(&limit);
        if ui.checkbox(&mut ticked, limit.line()).changed() {
            page.show(admin_page::limits_toggled(h, subject, limit), now);
        }
    }
}

fn draw_player(
    ui: &mut egui::Ui,
    page: &mut AdminPage,
    h: &Household,
    known: &Known,
    me: PublicKey,
    relays: &[String],
    now: u64,
) {
    heading(ui, PLAYER);
    ui.text_edit_singleline(&mut page.form.player_npub);
    let Some(pk) = admin_page::parse_key(&page.form.player_npub) else { return };
    who_label(ui, &pk, known);
    ui.horizontal(|ui| {
        if capability::approved(h, &pk, None) {
            ui.label(format!("{MAY_PLAY_HERE}: yes"));
        } else {
            ui.label(format!("{MAY_PLAY_HERE}: not yet"));
            if ui.button(SAY_YES).clicked() {
                page.show(Body::Approve { subject: pk, contact: None }, now);
            }
        }
    });
    ui.label(FRIEND);
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut page.form.friend_npub);
        if ui.button(SAY_YES_TO_FRIEND).clicked() {
            match admin_page::parse_key(&page.form.friend_npub) {
                Some(friend) => {
                    page.show(Body::Approve { subject: pk, contact: Some(friend) }, now);
                }
                None => page.set_note(Note::BadKey),
            }
        }
    });
    heading(ui, PERMISSIONS);
    let grants = capability::grants(h);
    for cap in capability::page_lines(h).into_iter().filter(|c| !c.is_machine_wide()) {
        grant_row(ui, page, h, Some(pk), cap, &grants, now);
    }
    heading(ui, LIMITS);
    limit_boxes(ui, page, h, Some(pk), now);
    let copied_to = capability::chat_copy(h, &pk).map(|(to, _)| to);
    let mut ticked = copied_to == Some(me);
    if ui.checkbox(&mut ticked, COPY_CHAT_TO_ME).changed() {
        match admin_page::chat_copy_toggled(h, pk, me, relays) {
            Ok(body) => {
                page.show(body, now);
            }
            Err(note) => page.set_note(note),
        }
    }
    if copied_to == Some(me)
        && let Some(sender) = crate::guardian_copy::sender_npub()
    {
        ui.label(copies_come_from(&crate::friends_ui::short_npub(&sender)));
    }
    if copied_to.is_some_and(|to| to != me) {
        ui.label(COPY_CHAT_ELSEWHERE);
    }
}

fn grant_row(
    ui: &mut egui::Ui,
    page: &mut AdminPage,
    h: &Household,
    subject: Option<PublicKey>,
    cap: capability::Capability,
    grants: &[capability::Grant],
    now: u64,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(cap.line());
        match grants.iter().find(|g| g.capability() == cap && g.subject() == subject) {
            Some(g) => {
                ui.colored_label(GOOD, IS_ON);
                if ui.button(REVOKE).clicked() {
                    page.show_about(admin_page::revoke_body(g.id()), Some(cap.line().to_string()), now);
                }
            }
            None => {
                ui.label(TURN_ON);
                for (label, scope) in [(ONCE, GrantScope::Once), (ALWAYS, GrantScope::Standing)] {
                    if ui.button(label).clicked()
                        && let Some(body) = admin_page::grant_body(h, subject, cap, scope)
                    {
                        page.show(body, now);
                    }
                }
            }
        }
    });
}

fn draw_everyone(ui: &mut egui::Ui, page: &mut AdminPage, h: &Household, now: u64) {
    heading(ui, EVERYONE);
    let grants = capability::grants(h);
    for cap in capability::page_lines(h).into_iter().filter(|c| c.is_machine_wide()) {
        grant_row(ui, page, h, None, cap, &grants, now);
    }
    let mut on = capability::approval_switch_on(h);
    if ui.checkbox(&mut on, SWITCH).changed() {
        page.show(Body::ApprovalSwitch { on }, now);
    }
    ui.label(LIMITS);
    limit_boxes(ui, page, h, None, now);
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{GUESTS}:"));
        let current = capability::guest_level(h);
        for level in [GuestLevel::Off, GuestLevel::LocalOnly, GuestLevel::LocalAndGrants] {
            if ui.selectable_label(current == level, level.line()).clicked() && current != level {
                page.show(admin_page::guests_set(h, level), now);
            }
        }
    });
}

fn draw_in_force(ui: &mut egui::Ui, page: &mut AdminPage, h: &Household, known: &Known, now: u64) {
    heading(ui, YESES);
    let yeses = capability::approvals(h);
    if yeses.is_empty() {
        ui.label(egui::RichText::new(NONE_YET).color(DIM));
    }
    for a in yeses {
        ui.horizontal_wrapped(|ui| {
            who_label(ui, &a.subject, known);
            let what = match &a.contact {
                None => MAY_PLAY_HERE.to_lowercase(),
                Some(c) => format!("may play with {}", who(c, known).0),
            };
            ui.label(&what);
            if ui.button(REVOKE).clicked() {
                page.show_about(admin_page::revoke_body(a.id), Some(what.clone()), now);
            }
        });
    }
    heading(ui, GRANTED);
    let grants = capability::grants(h);
    if grants.is_empty() {
        ui.label(egui::RichText::new(NONE_YET).color(DIM));
    }
    for g in grants {
        ui.horizontal_wrapped(|ui| {
            match g.subject() {
                Some(pk) => who_label(ui, &pk, known),
                None => {
                    ui.label(EVERYONE);
                }
            }
            ui.label(g.capability().line());
            if g.scope() == GrantScope::Once {
                ui.label(egui::RichText::new(UNTIL_CLOSED).color(DIM));
            }
            if ui.button(REVOKE).clicked() {
                page.show_about(admin_page::revoke_body(g.id()), Some(g.capability().line().to_string()), now);
            }
        });
    }
}
