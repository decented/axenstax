//! Synchronous calls only. The browser owns optional files and decoded audio.
//! A cache miss returns immediately so the calling cue can use synthesis.
//! The downloads never enqueue sounds to be played on completion.
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_name = axenstax_audio_attach)]
    fn js_attach(ctx: &web_sys::AudioContext) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = axenstax_audio_configure)]
    fn js_configure(
        quality: u8,
        master: f32,
        music: f32,
        effects: f32,
        ambience: f32,
    ) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = axenstax_audio_play)]
    fn js_play(name: &str, gain: f32, pan: f32, rate: f32) -> Result<bool, JsValue>;
    #[wasm_bindgen(catch, js_name = axenstax_audio_bed)]
    fn js_bed(name: &str, gain: f32) -> Result<bool, JsValue>;
    #[wasm_bindgen(catch, js_name = axenstax_audio_suspend)]
    fn js_suspend(paused: bool) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = axenstax_audio_offline_status)]
    fn js_offline_status() -> Result<String, JsValue>;
    #[wasm_bindgen(catch, js_name = axenstax_audio_offline_action)]
    fn js_offline_action(action: &str) -> Result<(), JsValue>;
}

pub(super) fn attach(ctx: &web_sys::AudioContext) {
    let _ = js_attach(ctx);
}

pub(super) fn configure(quality: u8, master: f32, music: f32, effects: f32, ambience: f32) {
    let _ = js_configure(quality, master, music, effects, ambience);
}

pub(super) fn play(name: &str, gain: f32, pan: f32, rate: f32) -> bool {
    js_play(name, gain, pan, rate).unwrap_or(false)
}

pub(super) fn bed(name: &str, gain: f32) -> bool {
    js_bed(name, gain).unwrap_or(false)
}

pub(super) fn suspend(paused: bool) {
    let _ = js_suspend(paused);
}

pub(super) fn offline_status() -> String {
    js_offline_status().unwrap_or_else(|_| "Audio packs unavailable".to_owned())
}

pub(super) fn offline_action(action: &str) {
    let _ = js_offline_action(action);
}
