//! Tier 3 S10a (G4b-1), decision 11: the web build has no network join. A keyless network join is
//! allowed only on the local network, and a browser cannot tell a local server from a stranger's
//! same-origin one, so the wasm "Join Game" arm, the kiosk auto-join and the browser's WebSocket
//! client are all gone. These tests read the engine's own source (the wasm arms cannot be compiled
//! on the host), and `tools/smoke/forbidden-symbol.mjs` checks the built bundle for the same things.

use std::path::Path;

const SOURCES: [(&str, &str); 6] = [
    ("game_loop.rs", include_str!("game_loop.rs")),
    ("remote_client.rs", include_str!("remote_client.rs")),
    ("lib.rs", include_str!("lib.rs")),
    ("menu.rs", include_str!("menu.rs")),
    ("wasm_auth.rs", include_str!("wasm_auth.rs")),
    ("web_main.rs", include_str!("web_main.rs")),
];

const WASM_ONLY: &str = "#[cfg(target_arch = \"wasm32\")]";
const NATIVE_ONLY: &str = "#[cfg(not(target_arch = \"wasm32\"))]";
/// The one wasm arm there may be: it refuses and dials nothing.
const WEB_REFUSAL: &str =
    "crate::menu::MenuAction::JoinGame(_) => menu_state.notice = Some(crate::menu::WEB_NO_JOIN.to_string()),";

/// Everything a browser join needs: nothing in the engine may name any of it.
const BROWSER_JOIN: [&str; 6] = [
    "ws_transport_web",
    "AXENSTAX_DEDICATED_WS",
    "dedicated_server_url",
    "has_js_signer",
    "js_sign_driver",
    "dedicated_autojoin_done",
];

#[test]
fn the_web_client_cannot_join_an_arbitrary_url() {
    // The browser's WebSocket client and its page hooks are not in the tree, and nothing names them.
    assert!(
        !Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ws_transport_web.rs").exists(),
        "the browser WebSocket client is gone"
    );
    for (file, src) in SOURCES {
        for name in BROWSER_JOIN {
            assert!(!src.contains(name), "{file} still names {name}, a browser join");
        }
    }

    // Every `Join Game` arm in the game loop is native only, and nothing wasm-gated dials out.
    for (file, src) in SOURCES {
        let lines: Vec<&str> = src.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let t = line.trim();
            if t.starts_with("crate::menu::MenuAction::JoinGame(") {
                let gate = lines[..i]
                    .iter()
                    .rev()
                    .map(|l| l.trim())
                    .find(|l| l.starts_with("#[") || !(l.starts_with("//") || l.is_empty()));
                let refusal = gate == Some(WASM_ONLY) && t == WEB_REFUSAL;
                assert!(
                    gate == Some(NATIVE_ONLY) || refusal,
                    "{file}:{}: a Join Game arm that is neither native only nor the web refusal",
                    i + 1
                );
            }
            if t == WASM_ONLY {
                let head: String = lines[i + 1..].iter().take(4).copied().collect::<Vec<_>>().join(" ");
                if lines[i + 1].trim() == WEB_REFUSAL {
                    continue;
                }
                for dial in ["JoinGame", "connect_websocket", "connect_ws", "RemoteClient::connect"] {
                    assert!(!head.contains(dial), "{file}:{}: a wasm-only item that joins ({dial}): {head}", i + 1);
                }
            }
        }
    }
}
