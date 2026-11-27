//! WASM auth — minimal Rust shim. The real auth flow lives in
//! `tools/sites/game/static/auth.js`; this module just exposes two hooks on
//! `window` so auth.js can hand off the verified pubkey and kick off the
//! engine once the user is signed in.

use wasm_bindgen::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use js_sys::Reflect;

use crate::save::WASM_PUBKEY;

/// Publish `window.__axenstax_set_pubkey(hex)` and `window.__axenstax_start()`.
///
/// Called once from `wasm_main` after the panic hook and logger are installed.
/// The returned `Closure`s are leaked via `forget()` — they live for the page
/// lifetime, which matches how `wasm-bindgen` intends single-use JS bindings.
pub fn register_boot_hooks() {
    let window = match web_sys::window() {
        Some(w) => w,
        None => {
            log::error!("wasm_auth: no window object");
            return;
        }
    };

    let set_pubkey = Closure::wrap(Box::new(|hex: String| {
        if hex.len() != 64 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            log::error!("set_pubkey: rejected invalid hex (len={})", hex.len());
            return;
        }
        let lower = hex.to_lowercase();
        WASM_PUBKEY.with(|p| *p.borrow_mut() = Some(lower.clone()));
        log::info!("auth: pubkey set {}…", &lower[..16]);
    }) as Box<dyn Fn(String)>);

    if let Err(e) = Reflect::set(
        &window,
        &JsValue::from_str("__axenstax_set_pubkey"),
        set_pubkey.as_ref().unchecked_ref(),
    ) {
        log::error!("wasm_auth: failed to publish set_pubkey: {e:?}");
    }
    set_pubkey.forget();

    let start = Closure::wrap(Box::new(|| {
        crate::web_main::start_engine();
    }) as Box<dyn Fn()>);

    if let Err(e) = Reflect::set(
        &window,
        &JsValue::from_str("__axenstax_start"),
        start.as_ref().unchecked_ref(),
    ) {
        log::error!("wasm_auth: failed to publish start: {e:?}");
    }
    start.forget();

    log::info!("wasm_auth: boot hooks registered");
}

/// Call `window.axenstax_exit_to_lobby()` — JS navigates back to the entrance
/// WITHOUT clearing the session cookie / cached pubkey, so the still-valid
/// Signet session is reused on return (no QR re-login). #5.
pub fn exit_to_lobby() {
    let window = match web_sys::window() {
        Some(w) => w,
        None => return,
    };
    let Ok(fn_val) = Reflect::get(&window, &JsValue::from_str("axenstax_exit_to_lobby")) else {
        log::warn!("exit_to_lobby: window.axenstax_exit_to_lobby missing");
        return;
    };
    let Ok(f) = fn_val.dyn_into::<js_sys::Function>() else {
        log::warn!("exit_to_lobby: axenstax_exit_to_lobby is not a function");
        return;
    };
    let _ = f.call0(&JsValue::NULL);
}
