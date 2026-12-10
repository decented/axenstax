//! The scripted rider: test tooling for the Gate between worlds (docs/testing/scripted-rider.md).
//!
//! Built only with `--features scripted-rider` (`required-features` in Cargo.toml), so a player build never
//! contains it. Everything it runs is the engine's own client and host, headless.

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    std::process::exit(axenstax_engine::scripted_rider::main());
}
