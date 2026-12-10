//! Tier 3 S11 H4 (decisions 11, 13) — who `plans_from_outside` admits, and the web gate's markers.

use super::*;

/// Decision 11 — `members` is the host, every local seat and the host's Kin and Kith; never a Ken contact or a
/// stranger. `host` is seat 0 alone; `anyone` is everyone.
#[test]
fn members_are_kin_kith_and_local_seats_never_ken() {
    let joiner = |contact| Who { host: false, local_seat: false, contact };
    let m = PlansFromOutside::Members;
    assert!(m.admits(Who::local(0)) && m.admits(Who::local(1)) && m.admits(Who::local(3)));
    assert!(m.admits(joiner(Some(Tier::Kin))) && m.admits(joiner(Some(Tier::Kith))));
    assert!(!m.admits(joiner(Some(Tier::Ken))), "a Ken contact is not a member");
    assert!(!m.admits(joiner(Some(Tier::Stranger))) && !m.admits(joiner(None)));
    let h = PlansFromOutside::Host;
    assert!(h.admits(Who::local(0)) && !h.admits(Who::local(1)) && !h.admits(joiner(Some(Tier::Kin))));
    assert!([Who::local(2), joiner(None), joiner(Some(Tier::Ken))].into_iter().all(|w| PlansFromOutside::Anyone.admits(w)));
    for p in PlansFromOutside::ALL {
        assert_eq!(PlansFromOutside::from_word(p.word()), Some(p));
    }
}

/// Decision 13 (B §9) — the web build carries no plan-file or mark code: every native-only S11 marker (the mark
/// and claim domains, the Plan file's refusal words, the native files, the file's extension, the Drafting
/// Table's and the host's native-only words, the policy's flag), taken from the constants themselves, is a row
/// of the bundle gate
/// `tools/smoke/forbidden-symbol.mjs` (which `check.sh` runs over the trunk build), and every module that
/// defines one compiles out of the web build. The design-hash and chain-link domains (`plan_wash`), which the web
/// shares on purpose, are not listed.
#[test]
fn the_web_build_contains_no_plan_file_or_gate_code() {
    let text = |b: &[u8]| std::str::from_utf8(b).unwrap().to_string();
    let markers = [
        text(crate::plan_mark::MARK_DOMAIN),
        text(crate::plan_mark::CLAIM_DOMAIN),
        crate::plan_file::FileRefusal::Malformed.words().to_string(),
        crate::plan_mark::SECRETS_FILE.to_string(),
        crate::folio::FOLIO_FILE.to_string(),
        crate::refused_marks::FILE_NAME.to_string(),
        crate::plan_file::FILE_EXT.to_string(),
        crate::drafting::DRAW_FROM_YOUR_FOLIO.to_string(),
        crate::plan_file_action::OPEN_A_PLAN_FILE.to_string(),
        crate::refused_marks::REFUSE_THIS_MARK.to_string(),
        FLAG.trim_start_matches('-').to_string(),
    ];
    let gate = crate::copy_lint::read_repo_file("tools/smoke/forbidden-symbol.mjs");
    for m in &markers {
        assert!(gate.contains(&format!("[\"{m}\", ")), "{m:?} is a forbidden row of the web bundle gate");
    }
    assert!(!gate.contains("[\"AxeNStax/plan-design/v1\""), "the design hash compiles on both targets on purpose");
    let link = text(crate::plan_wash::LINK_DOMAIN);
    assert!(!gate.contains(&format!("[\"{link}\", ")), "the chain-link rule compiles on both targets on purpose (S11b R14)");

    // Each defining module is compiled out of wasm: by its declaration in lib.rs, or a file-level cfg.
    let lib = crate::copy_lint::read_repo_file("game/engine/src/lib.rs");
    const NATIVE: &str = "#[cfg(not(target_arch = \"wasm32\"))]";
    for module in ["plans_from_outside", "refused_marks", "plan_file", "folio", "drafting", "plan_file_action", "plan_file_game", "drafting_ui"] {
        let decl = format!("mod {module};");
        let at = lib.find(&decl).unwrap_or_else(|| panic!("{decl} in lib.rs"));
        let before = lib[..at].trim_end().lines().last().unwrap_or("");
        let file = crate::copy_lint::read_repo_file(&format!("game/engine/src/{module}.rs"));
        assert!(before.trim() == NATIVE || file.contains("#![cfg(not(target_arch = \"wasm32\"))]"), "{module} is native only");
    }
    // `plan_mark.rs` is shared (a web build decodes a mark key): its domains and messages are each native only,
    // and the secrets file lives in its native module.
    let mark = crate::copy_lint::read_repo_file("game/engine/src/plan_mark.rs");
    for item in ["pub const MARK_DOMAIN", "pub const CLAIM_DOMAIN", "pub fn mark_message", "pub fn claim_message", "mod native {"] {
        let at = mark.find(item).unwrap_or_else(|| panic!("{item} in plan_mark.rs"));
        let line = mark[..at].trim_end().lines().last().unwrap_or("");
        assert!(line.trim_start().starts_with(NATIVE), "{item} is native only: {line}");
    }
}

/// Tier 3 S12a (J4, B §9) — the web build carries no Gate crossing code: the departure check and the crossing
/// (`gate_travel*`, `join_rules::crossing_verdict`), the arch window and the host's setter (`gates_host`), and
/// the per-client gate message (packet 84: its type, its send and its read). Every native-only line of theirs,
/// taken from the constants themselves, and the message's type name are rows of the bundle gate
/// `tools/smoke/forbidden-symbol.mjs`; every module that defines one compiles out of the web build, and so do
/// the message's type and the shared modules' items that send or hold it. The shared parts (the blocks, the
/// lines field, the layout, the lamp's state and its hover line, packet 83) are not listed: a web world loads
/// a save with arches in it and shows them dark.
#[test]
fn the_web_build_contains_no_gate_crossing_code() {
    use crate::{gate_travel as t, gate_travel_ui as ui};
    let packet = std::any::type_name::<crate::gates_wire::GateEnteredPacket>().rsplit("::").next().unwrap();
    let markers = [
        t::NO_KEY_YET,
        t::HOSTING_OTHERS,
        t::SCREEN_GUESTS,
        t::WORLD_MOVED,
        t::NEEDS_RUN_UP,
        t::ONE_LINE,
        t::LINE_CLOSED,
        t::IN_YOUR_LIST,
        crate::join_rules::NO_RAILWAY,
        ui::RIDING_TO,
        ui::NO_LINE_SET,
        ui::LINE_TO,
        ui::LAMP_GREEN,
        ui::NO_CONTACTS,
        ui::SET_A_LINE,
        ui::CLEAR_THE_LINE,
        packet,
    ];
    let gate = crate::copy_lint::read_repo_file("tools/smoke/forbidden-symbol.mjs");
    for m in markers {
        // The gate reads the bundle as latin1: a marker with a non-ASCII character could never match.
        assert!(m.is_ascii(), "{m:?} is plain ASCII, so the bundle gate can find it");
        assert!(gate.contains(&format!("[\"{m}\", ")), "{m:?} is a forbidden row of the web bundle gate");
    }
    for shared in [crate::gate_lamp::A_LINE_ELSEWHERE, crate::gates::NO_LINE, ui::ARCH_TITLE, "GateStatePacket"] {
        assert!(!gate.contains(&format!("[\"{shared}\"")), "{shared:?} is shared on purpose (or a block's name)");
    }

    const NATIVE: &str = "#[cfg(not(target_arch = \"wasm32\"))]";
    const FILE_NATIVE: &str = "#![cfg(not(target_arch = \"wasm32\"))]";
    let lib = crate::copy_lint::read_repo_file("game/engine/src/lib.rs");
    for module in ["gate_travel", "gate_travel_game", "gate_travel_ui", "gates_host", "join_rules"] {
        let decl = format!("mod {module};");
        let at = lib.find(&decl).unwrap_or_else(|| panic!("{decl} in lib.rs"));
        let before = lib[..at].trim_end().lines().last().unwrap_or("");
        let file = crate::copy_lint::read_repo_file(&format!("game/engine/src/{module}.rs"));
        assert!(before.trim() == NATIVE || file.contains(FILE_NATIVE), "{module} is native only");
    }
    // The D6/D7 half and packet 84's send live in `hosted_server/gate_join.rs`, declared native only.
    let hosted = crate::copy_lint::read_repo_file("game/engine/src/hosted_server.rs");
    let at = hosted.find("mod gate_join;").expect("mod gate_join; in hosted_server.rs");
    // From the start of the declaration's line (it may carry a visibility, `pub(crate) mod gate_join;`).
    let line_start = hosted[..at].rfind('\n').map_or(0, |n| n + 1);
    assert_eq!(hosted[..line_start].trim_end().lines().last().map(str::trim), Some(NATIVE), "gate_join is native only");
    assert!(crate::copy_lint::read_repo_file("game/engine/src/hosted_server/gate_join.rs").contains("fn send_gate_rides"));

    // Each item of packet 84 in a shared file is native only: every occurrence, with its attributes and
    // comments above it read until the cfg.
    let native_at = |file: &str, item: &str, count: usize| {
        let src = crate::copy_lint::read_repo_file(&format!("game/engine/src/{file}"));
        let found: Vec<usize> = src.match_indices(item).map(|(i, _)| i).collect();
        assert_eq!(found.len(), count, "{item:?} occurs {count} time(s) in {file}");
        for at in found {
            let mut above = src[..at].trim_end().lines().rev().map(str::trim);
            let native = above.by_ref().take_while(|l| l.starts_with("#[") || l.starts_with("//")).any(|l| l == NATIVE);
            assert!(native, "{item:?} in {file} is native only");
        }
    };
    native_at("gates_wire.rs", "pub struct GateEnteredPacket", 1);
    native_at("gates_wire.rs", "impl GateEnteredPacket", 1);
    native_at("remote_client.rs", "gate_entered: Option<", 1);
    native_at("remote_client.rs", "gate_entered: None,", 2);
    native_at("remote_client.rs", "PacketType::GateEntered =>", 1);
    native_at("remote_client.rs", "pub fn take_gate_entered", 1);
    native_at("hosted_server.rs", "self.send_gate_rides(", 1);
}
