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

/// Decision 13 (B §9) — the web build carries no plan-file or mark code: every native-only S11 marker (the mark,
/// claim and file-link domains, the native files, the file's extension, the Drafting Table's and the host's
/// native-only words, the policy's flag), taken from the constants themselves, is a row of the bundle gate
/// `tools/smoke/forbidden-symbol.mjs` (which `check.sh` runs over the trunk build), and every module that
/// defines one compiles out of the web build. The design-hash domain, which the web shares on purpose, is not
/// listed.
#[test]
fn the_web_build_contains_no_plan_file_or_gate_code() {
    let text = |b: &[u8]| std::str::from_utf8(b).unwrap().to_string();
    let markers = [
        text(crate::plan_mark::MARK_DOMAIN),
        text(crate::plan_mark::CLAIM_DOMAIN),
        text(crate::plan_file::LINK_DOMAIN),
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
