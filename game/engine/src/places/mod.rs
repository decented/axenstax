//! Places: the land a Hearth claims, and the turn it makes (Living World Tier 3,
//! spec `2026-11-15-living-world-tier3-the-turn.md` §3, §4, §5.1, §6, §11).
//!
//! This is the pure core: the Place table, the integer step, Life's scan and
//! ease, capacity, the land table and asks, the boons and `safe_at`, and the
//! saved layout. No `World`, no `GameState`, no I/O; it compiles for the web
//! build too. Integers and `BTreeMap`s only (nothing here is a float, a hash map
//! or a clock), so a saved and restored table steps exactly as an uninterrupted
//! one does.

// BRIDGE: the engine wiring (World::places, the Places step phase, field 64) —
// replace when S1's next steps call these items; then this allow goes.
#![allow(dead_code)]

pub mod boons;
pub mod capacity;
pub mod grove;
pub mod hearth;
pub mod hooks;
pub mod land;
pub mod materials;
pub mod mill;
pub mod protect;
pub mod saved;
pub mod scan;
pub mod standing;
pub mod state;
pub mod step;
pub mod village;
pub mod works;

pub use hooks::{free_here, paid_cells};
// Tier 3 S6a (decision 8) — the copy's price; its caller, `plan_copy::take_local`, is step F3's.
#[cfg_attr(not(test), expect(unused_imports, reason = "the plaque copy's price, called by take_local (S6a step F3)"))]
pub use hooks::copy_is_free;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_client;
#[cfg(test)]
mod tests_fed;
#[cfg(test)]
mod tests_hearth;
#[cfg(test)]
mod tests_life;
#[cfg(test)]
mod tests_saved;
#[cfg(test)]
mod tests_standing;
#[cfg(test)]
mod tests_view;
