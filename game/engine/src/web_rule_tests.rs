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

/// Target-specific defaults are easy to re-enable via a shared dependency.
/// Guard the direct feature choices here. Measure the actual release in bundle-size.mjs.
#[test]
fn browser_dependencies_keep_webgpu_and_the_existing_image_readers() {
    fn features(dep: &toml::Value) -> std::collections::BTreeSet<&str> {
        assert_eq!(dep["default-features"].as_bool(), Some(false));
        dep["features"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect()
    }

    let manifest: toml::Value = toml::from_str(include_str!("../Cargo.toml")).unwrap();
    let common = &manifest["dependencies"];
    let web = &manifest["target"][r#"cfg(target_arch = "wasm32")"#]["dependencies"];
    let native = &manifest["target"][r#"cfg(not(target_arch = "wasm32"))"#]["dependencies"];
    let window = &common["egui-winit"];
    assert_eq!(window["default-features"].as_bool(), Some(false));
    assert!(window.get("features").is_none() && web.get("egui-winit").is_none());
    let links = features(&native["egui-winit"]);
    assert!(links.contains("links") && links.contains("clipboard"));
    for name in ["egui-wgpu", "image"] {
        assert!(common.get(name).is_none(), "{name} must keep its native defaults off the web");
    }
    let gpu = features(&common["wgpu"]);
    assert!(gpu.contains("webgpu") && gpu.contains("wgsl"));
    let ui = features(&web["egui-wgpu"]);
    assert!(ui.contains("winit") && ui.contains("fragile-send-sync-non-atomic-wasm"));
    for set in [gpu, ui] {
        assert!(!set.contains("webgl") && !set.contains("default"));
    }

    let image = features(&web["image"]);
    for reader in [
        "bmp", "dds", "exr", "ff", "gif", "hdr", "ico", "jpeg", "png", "pnm", "qoi", "tga", "tiff", "webp",
    ] {
        assert!(image.contains(reader), "lost the {reader} decoder");
    }
    for unused in ["default", "default-formats", "avif", "rayon"] {
        assert!(!image.contains(unused), "browser enabled image/{unused}");
    }
}
