//! The scripted rider's own unit tests (the GPU runs against in-process hosts are in
//! `test_game_harness/tests/scripted_rider.rs`).
use super::*;

fn args(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_string).collect()
}

const NPUB_HEX: &str = "7e7e9c42a91bfef19fa929e5fda1b72e0ebc1a4c1141673e2794234d86addf4e";

#[test]
fn options_name_a_role_and_a_world() {
    let o = Opts::parse(&args("host --world b-world --fixture --print-invite --commands /tmp/cmds")).unwrap();
    assert_eq!((o.role, o.world.as_deref(), o.fixture, o.print_invite), (Role::Host, Some("b-world"), true, true));
    for bad in ["../x", "/tmp/w", "a/b", ".hidden", "_x", "", "a b"] {
        assert!(Opts::parse(&[String::from("ride"), "--world".into(), bad.into()]).is_err(), "{bad:?} is no folder name");
    }
    assert_eq!(o.commands.as_deref(), Some(std::path::Path::new("/tmp/cmds")));
    let o = Opts::parse(&args(&format!("ride --world home --arch 1,-2,3 --line {NPUB_HEX} --signin-timeout 9"))).unwrap();
    assert_eq!((o.arch, o.signin_timeout), (Some((1, -2, 3)), Duration::from_secs(9)));
    assert_eq!(o.line.map(hex::encode).as_deref(), Some(NPUB_HEX));
    assert!(Opts::parse(&args("ride")).is_err(), "a ride needs its world");
    assert!(Opts::parse(&args("visit")).is_err(), "a visit needs its invite");
    assert!(Opts::parse(&args("host --world w --skip-admission")).is_err(), "no flag outside the list is taken");
    assert!(Opts::parse(&args("fly --world w")).is_err());
}

/// The tool has no flag that skips a check: every flag it takes is one of these.
#[test]
fn the_flags_are_these_and_none_skips_a_check() {
    let flags: Vec<&str> = USAGE.split_whitespace().filter(|w| w.trim_start_matches('[').starts_with("--")).map(|w| w.trim_start_matches('[').trim_end_matches(']')).collect();
    let mut flags: Vec<&str> = flags.into_iter().collect();
    flags.sort_unstable();
    flags.dedup();
    assert_eq!(flags, ["--arch", "--commands", "--create", "--fixture", "--invite", "--line", "--print-invite", "--signin-timeout", "--world"]);
}

#[test]
fn commands_are_plain_or_json() {
    let p = |s: &str| parse_command(s);
    assert_eq!(p("ride"), Ok(Command::Ride));
    assert_eq!(p("  quit \n"), Ok(Command::Quit));
    assert_eq!(p(r#"{"cmd":"status"}"#), Ok(Command::Status));
    let pk = events::parse_persona(NPUB_HEX).unwrap();
    assert_eq!(p(&format!("set_line {NPUB_HEX}")), Ok(Command::SetLine(pk)));
    let npub = events::npub(&pk).unwrap();
    assert!(npub.starts_with("npub1"));
    assert_eq!(p(&format!(r#"{{"cmd":"set_line","to":"{npub}"}}"#)), Ok(Command::SetLine(pk)));
    assert_eq!(p("clear_line"), Ok(Command::ClearLine));
    assert_eq!(p("go_back"), Ok(Command::GoBack));
    assert!(p("set_line").is_err());
    assert!(p("set_line npub1notakey").is_err());
    assert!(p("teleport 0 0 0").is_err());
}

#[test]
fn an_event_is_one_json_line_with_its_name_and_time() {
    let e = events::event(std::time::Instant::now(), "joined", serde_json::json!({ "host": "npub1x" }));
    let line = e.to_string();
    assert!(!line.contains('\n'));
    let back: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(back["event"], "joined");
    assert_eq!(back["host"], "npub1x");
    assert!(back["t"].is_number());
    assert_eq!(events::lamp_name(crate::gates::Lamp::LitForYou), "lit_for_you");
}

/// The fixture arch is one the game itself takes as laid out (D11), its keystone 3 above the buffer.
#[test]
fn the_fixture_arch_is_laid_out() {
    let mut w = crate::world::World::new();
    let k = drive::build_arch(&mut w, (8, 120, 8));
    assert_eq!(crate::gates::buffer_of(k), (8, 120, 8));
    let layout = crate::gates::layout_of(&w, k).expect("laid out");
    assert_eq!((layout.out, layout.cells), ((0, -1), crate::gates::RUN_UP_CELLS as i32));
}

/// Not in the player build: the feature is off by default, the binary requires it, the module is declared
/// only under it (or the tests), the two widened engine seams name it, and check.sh greps the built engine for
/// the marker.
#[test]
fn the_rider_is_never_in_a_player_build() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let manifest: toml::Value = toml::from_str(&cargo).unwrap();
    let default = manifest["features"]["default"].as_array().unwrap();
    assert!(default.is_empty(), "no default features: {default:?}");
    let bins = manifest["bin"].as_array().unwrap();
    let rider = bins.iter().find(|b| b["name"].as_str() == Some("axenstax-rider")).expect("the rider binary");
    assert_eq!(rider["required-features"].as_array().unwrap()[0].as_str(), Some("scripted-rider"));
    let engine = bins.iter().find(|b| b["name"].as_str() == Some("axenstax-engine")).expect("the engine binary");
    assert!(engine.get("required-features").is_none());

    let lib = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    let decl = lib.lines().position(|l| l.trim() == "pub mod scripted_rider;").expect("declared once");
    assert_eq!(
        lib.lines().nth(decl - 1).map(str::trim),
        Some(r#"#[cfg(all(any(test, feature = "scripted-rider"), not(target_arch = "wasm32")))]"#)
    );
    // Every mention of the feature outside this module, file by file: the declaration, the headless client and
    // the packet-84 peek, and nothing else.
    let mut seen = Vec::new();
    for dir in walk(&root.join("src")) {
        let rel = dir.strip_prefix(root).unwrap().to_string_lossy().to_string();
        if rel.starts_with("src/scripted_rider/") || rel.starts_with("src/bin/") {
            continue;
        }
        let text = std::fs::read_to_string(&dir).unwrap();
        let n = text.matches(r#"feature = "scripted-rider""#).count();
        if n > 0 {
            seen.push((rel, n));
        }
    }
    seen.sort();
    assert_eq!(seen, [("src/lib.rs".to_string(), 2), ("src/remote_client.rs".to_string(), 1)], "the engine's seams for the rider");
    let check = std::fs::read_to_string(root.join("../../check.sh")).unwrap();
    assert!(check.contains("axenstax-scripted-rider"), "check.sh greps the engine binary for the marker");
    assert!(MARKER.starts_with("axenstax-scripted-rider"));
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
    out
}
