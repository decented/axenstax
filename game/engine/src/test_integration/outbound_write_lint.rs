//! Tier 3 S17 (B27) — `nothing_is_stored_on_a_server_the_player_does_not_own`: a source lint over production code
//! (read with `tick_determinism_lint::production_lines`, files under `pace_lint::rust_files`, test modules left out)
//! that lists every outbound write the survey in the between-worlds spec §1a found, each with its class:
//!
//! - `HANDSHAKE`: setup a join needs, on an ephemeral kind or with nothing left resting (rendezvous 20900/20901);
//! - `SIGN-IN`: identity events signed for a join, a pairing or a local record (21236, 30420, 27421 to 27424, and
//!   S14's 27425, the maker's name written into a Plan file on their own disk, never published);
//! - `DIRECT-TO-HOST`: signed and carried over the live link to the host, never to a relay;
//! - `OPERATOR-ANNOUNCE`: the Server Card, kind 30422, the operator's opt-in `--announce` (red line 1; OWNER CALL
//!   open: it defaults to public relays);
//! - `HOST-ROOM`: the KithMoot `/room` bridge, the host's own relays from `AXENSTAX_ROOM_RELAYS` (OWNER CALL open);
//! - `HANDOVER-SEALED`: the kind 1099 handover certificates, NIP-44 sealed and carrying a NIP-40 expiration at the
//!   root's expiry (S17), so a relay may drop them when the handover can no longer complete;
//! - `GUARDIAN-COPY`: a child's own chat (said and heard), copied by the child's own client to the guardian an
//!   admin of this computer named, as a NIP-17 gift wrap sealed to the guardian, on the relays the admin's record
//!   names (the family's own, never AxeNStax's), with a NIP-40 expiration 30 days out (world-chat spec §3.4, GC-1);
//! - `READ-ONLY`: an HTTP client that only GETs (no write).
//!
//! What it checks: every `EventBuilder` kind, every relay publish frame (`["EVENT", ev]`), every caller of a publish
//! function, every room post and every HTTP client file is on a table below; an unknown one fails naming the file
//! and asking for a class, and a stale row fails too, so the tables stay the true list. An HTTP write method
//! (`post`, `put`, `patch`, `delete`) fails anywhere. The vendored crates are classed whole: `signet_nip46_client`
//! is SIGN-IN (kind 24133 to the signer's relays) and `decented_net` (Fray) is HANDSHAKE (20910/20911 room codes).
//! Matching is on the kind constant and the function name, never on a line number.

use super::pace_lint::{rust_files, src_dir, test_files};
use super::tick_determinism_lint::production_lines;
use std::collections::BTreeSet;

/// Every `EventBuilder` in production code: (file, the kind it builds, class).
const KINDS: &[(&str, &str, &str)] = &[
    ("admin/records.rs", "Kind::Custom(ADMIN_RECORD_KIND)", "SIGN-IN"),
    ("console_auth.rs", "Kind::Custom(CONSOLE_LOGIN_KIND)", "SIGN-IN"),
    ("persona_gate.rs", "Kind::Custom(AUTH_EVENT_KIND as u16)", "SIGN-IN"),
    ("signet/native_signer.rs", "Kind::Custom(AUTH_EVENT_KIND as u16)", "SIGN-IN"),
    ("runtime_identity.rs", "Kind::Custom(ATTESTATION_KIND)", "SIGN-IN"),
    ("server_identity/attestation.rs", "Kind::Custom(ATTESTATION_KIND)", "SIGN-IN"),
    ("server_identity/claim.rs", "Kind::Custom(CLAIM_KIND)", "SIGN-IN"),
    ("server_identity/admin.rs", "Kind::Custom(ADMIN_CMD_KIND)", "SIGN-IN"),
    ("rendezvous/payload.rs", "Kind::Custom(kind)", "HANDSHAKE"),
    ("server_identity/server_card.rs", "Kind::Custom(CARD_KIND)", "OPERATOR-ANNOUNCE"),
    ("server_identity/server_card.rs", "Kind::EventDeletion", "OPERATOR-ANNOUNCE"),
    ("handover/crypto.rs", "Kind::Custom(super::STORED_KIND)", "HANDOVER-SEALED"),
    ("handover/checkpoint/admission.rs", "Kind::Custom(super::super::STORED_KIND)", "DIRECT-TO-HOST"),
    ("handover/live/recipient.rs", "Kind::Custom(crate::handover::STORED_KIND)", "DIRECT-TO-HOST"),
    ("handover/live/retained.rs", "Kind::Custom(crate::handover::STORED_KIND)", "DIRECT-TO-HOST"),
    ("handover/live/source/offer.rs", "Kind::Custom(crate::handover::STORED_KIND)", "DIRECT-TO-HOST"),
    ("plan_name.rs", "Kind::Custom(PLAN_NAME_KIND)", "SIGN-IN"),
    // 2026-12 security review: an invite's player attestation, rebuilt from the link to check it; never published.
    ("invite.rs", "Kind::Custom(ATTESTATION_KIND)", "SIGN-IN"),
    ("guardian_copy.rs", "private_msg_rumor", "GUARDIAN-COPY"),
    ("guardian_copy.rs", "gift_wrap", "GUARDIAN-COPY"),
];

/// The files that build a relay publish frame `["EVENT", <event>]`: (file, class).
const FRAME_WRITERS: &[(&str, &str)] = &[
    ("nostr_frames.rs", "HANDSHAKE"),
    ("server_identity/admin_relay.rs", "OPERATOR-ANNOUNCE"),
    ("handover/stored.rs", "HANDOVER-SEALED"),
];

/// The publish functions, and every production caller: (file, function, class).
const PUBLISH_FNS: &[&str] = &["event_frame(", "publish_event(", "publish_readback(", "publish_retired(", "copy_retired("];
const PUBLISH_CALLERS: &[(&str, &str, &str)] = &[
    ("nostr_frames.rs", "event_frame(", "HANDSHAKE"),
    ("rendezvous/relay_client.rs", "event_frame(", "HANDSHAKE"),
    ("server_identity/admin_relay.rs", "publish_event(", "OPERATOR-ANNOUNCE"),
    ("server_card_publish.rs", "publish_event(", "OPERATOR-ANNOUNCE"),
    ("guardian_copy.rs", "publish_event(", "GUARDIAN-COPY"),
    ("server_main.rs", "publish_event(", "SIGN-IN"),
    ("handover/stored.rs", "publish_readback(", "HANDOVER-SEALED"),
    ("handover/stored.rs", "publish_retired(", "HANDOVER-SEALED"),
    ("handover/stored.rs", "copy_retired(", "HANDOVER-SEALED"),
    ("handover/live/source/publish.rs", "publish_readback(", "HANDOVER-SEALED"),
    ("handover/live/resumer.rs", "publish_retired(", "HANDOVER-SEALED"),
    ("handover/live/resumer.rs", "copy_retired(", "HANDOVER-SEALED"),
];

/// Room posts (a line handed to the KithMoot child): (file, class).
const ROOM_POSTERS: &[(&str, &str)] = &[("hosted_server.rs", "HOST-ROOM")];

/// HTTP clients: (file, class). Each only GETs.
const HTTP_CLIENTS: &[(&str, &str)] =
    &[("update_check.rs", "READ-ONLY"), ("self_update.rs", "READ-ONLY"), ("mc_import.rs", "READ-ONLY")];

fn production_files() -> Vec<(String, String)> {
    let src = src_dir();
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let tests = test_files(&files);
    files
        .iter()
        .filter(|f| !tests.contains(*f))
        .filter(|f| !f.components().any(|c| c.as_os_str() == "test_integration"))
        // A test file reached by `#[path = "../x_tests.rs"]` (which `test_files` does not resolve) or a test rig.
        .filter(|f| {
            let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            !name.ends_with("_tests.rs") && !name.ends_with("test_rig.rs")
        })
        .map(|f| {
            let rel = f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
            let mut text = std::fs::read_to_string(f).expect("read");
            // A file's own top-level test module (`#[cfg(test)]` then `mod <name>` at column 0) ends its
            // production code: `production_lines` cuts comments at `//`, which a URL inside a test string
            // also holds, and would then lose the module's closing brace.
            if let Some(i) = text.rfind("\n#[cfg(test)]\nmod ") {
                let line = text[i + 1..].lines().nth(1).unwrap_or("");
                if line.trim_end().ends_with('{') {
                    text.truncate(i);
                }
            }
            let prod = production_lines(&text).into_iter().map(|(_, l)| l).collect::<Vec<_>>().join("\n");
            (rel, prod)
        })
        .collect()
}

/// The kind expression after each `EventBuilder::new(` (or the constructor's name for another one).
fn built_kinds(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = code;
    while let Some(i) = rest.find("EventBuilder::") {
        rest = &rest[i + "EventBuilder::".len()..];
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        let after = &rest[name.len()..];
        if !after.starts_with('(') {
            continue;
        }
        if name == "new" {
            let arg = after[1..].trim_start();
            out.push(arg.split([',', '\n']).next().unwrap_or("").trim().to_string());
        } else {
            out.push(name);
        }
    }
    out
}

/// A two-element publish frame `["EVENT", <one expression>]` (a reader's frame has a subscription id too).
fn builds_publish_frame(code: &str) -> bool {
    code.match_indices("[\"EVENT\",").any(|(i, _)| {
        let tail = &code[i + "[\"EVENT\",".len()..];
        let Some(end) = tail.find(']') else { return false };
        let inner = tail[..end].trim();
        !inner.is_empty() && !inner.contains(',') && !inner.contains('"')
    })
}

#[test]
fn nothing_is_stored_on_a_server_the_player_does_not_own() {
    let files = production_files();
    let mut problems = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let ask = "add it to a table in test_integration/outbound_write_lint.rs with a class (HANDSHAKE, SIGN-IN, \
               DIRECT-TO-HOST, OWN-KEEP, OPERATOR-ANNOUNCE, HOST-ROOM, HANDOVER-SEALED, GUARDIAN-COPY), and to the between-worlds \
               spec §1a survey; a write that rests on a server the player does not own has no class";
    for (file, code) in &files {
        for kind in built_kinds(code) {
            if KINDS.iter().any(|(f, k, _)| f == file && *k == kind) {
                seen.insert(format!("kind {file} {kind}"));
            } else {
                problems.push(format!("{file}: an unknown event kind `{kind}` is built; {ask}"));
            }
        }
        if builds_publish_frame(code) {
            if FRAME_WRITERS.iter().any(|(f, _)| f == file) {
                seen.insert(format!("frame {file}"));
            } else {
                problems.push(format!("{file}: builds a relay publish frame [\"EVENT\", ..]; {ask}"));
            }
        }
        for func in PUBLISH_FNS {
            if code.contains(func) {
                if PUBLISH_CALLERS.iter().any(|(f, p, _)| f == file && p == func) {
                    seen.insert(format!("call {file} {func}"));
                } else {
                    problems.push(format!("{file}: calls the relay publish `{func}..)`; {ask}"));
                }
            }
        }
        if code.contains("OutboundLine {") && !file.starts_with("world_room") {
            if ROOM_POSTERS.iter().any(|(f, _)| f == file) {
                seen.insert(format!("room {file}"));
            } else {
                problems.push(format!("{file}: posts a line to a KithMoot room; {ask}"));
            }
        }
        if code.contains("ureq::") {
            if HTTP_CLIENTS.iter().any(|(f, _)| f == file) {
                seen.insert(format!("http {file}"));
            } else {
                problems.push(format!("{file}: an unknown HTTP client; {ask}"));
            }
        }
        for write in [".post(", ".put(", ".patch(", ".delete(", "ureq::post", "ureq::put", "\"POST\"", "\"PUT\"", "\"PATCH\""] {
            if code.contains("ureq::") && code.contains(write) {
                problems.push(format!("{file}: an HTTP write `{write}`; the game writes nothing over HTTP; {ask}"));
            }
        }
    }
    let rows = KINDS.iter().map(|(f, k, _)| format!("kind {f} {k}"))
        .chain(FRAME_WRITERS.iter().map(|(f, _)| format!("frame {f}")))
        .chain(PUBLISH_CALLERS.iter().map(|(f, p, _)| format!("call {f} {p}")))
        .chain(ROOM_POSTERS.iter().map(|(f, _)| format!("room {f}")))
        .chain(HTTP_CLIENTS.iter().map(|(f, _)| format!("http {f}")));
    for row in rows {
        if !seen.contains(&row) {
            problems.push(format!("stale row `{row}`: nothing in production code matches it; remove it (and from §1a)"));
        }
    }
    assert!(problems.is_empty(), "outbound writes without a class:\n{}", problems.join("\n"));
}

#[test]
fn the_outbound_scan_sees_what_it_looks_for() {
    assert_eq!(built_kinds("EventBuilder::new(\n  Kind::Custom(X), c)"), vec!["Kind::Custom(X)".to_string()]);
    assert_eq!(built_kinds("EventBuilder::text_note(c)"), vec!["text_note".to_string()]);
    assert!(builds_publish_frame("json!([\"EVENT\", ev])"));
    assert!(!builds_publish_frame("Some(\"EVENT\") if x"));
    assert!(!builds_publish_frame("json!([\"EVENT\", id, ev])"));
}

/// GC-1: the guardian copy is a known write, classed GUARDIAN-COPY, and what it publishes expires.
#[test]
fn the_guardian_copy_site_is_classed_and_expires() {
    let files = production_files();
    let (_, code) = files.iter().find(|(f, _)| f == "guardian_copy.rs").expect("guardian_copy.rs is production code");
    let kinds = built_kinds(code);
    assert!(!kinds.is_empty(), "the copy builds its events in guardian_copy.rs");
    for k in &kinds {
        assert!(
            KINDS.iter().any(|(f, kind, class)| *f == "guardian_copy.rs" && kind == k && *class == "GUARDIAN-COPY"),
            "guardian_copy.rs builds {k} without the GUARDIAN-COPY class"
        );
    }
    assert!(PUBLISH_CALLERS.contains(&("guardian_copy.rs", "publish_event(", "GUARDIAN-COPY")));
    assert!(code.contains("Tag::expiration("), "a copy batch carries a NIP-40 expiration");
}
