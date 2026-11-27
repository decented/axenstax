//! The game's in-memory table of `Once` grants.

use std::path::{Path, PathBuf};

#[cfg(test)]
use super::paths::AdminPaths;
use super::store::Row;

// ─── `Once` grants (D-G4a-1) ────────────────────────────────────────────────

/// The process's `Once` grants: ONE table shared by every [`HouseholdStore`] the game opens (the
/// join rules, the doors, chat, the persona gate, the grown-ups page), keyed by the household's
/// `grants.json` path, with a generation that moves at every change so a long-lived store sees
/// it at its next question. Never written to disk: it ends when the game closes
/// ([`end_once_grants`]), and a revoke of a `Once` grant's record ends it at once (the fold).
struct OnceTable {
    generation: u64,
    rows: Vec<(PathBuf, Row)>,
}

static ONCE_GRANTS: std::sync::Mutex<OnceTable> =
    std::sync::Mutex::new(OnceTable { generation: 0, rows: Vec::new() });

fn once_table() -> std::sync::MutexGuard<'static, OnceTable> {
    ONCE_GRANTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(super) fn once_generation() -> u64 {
    once_table().generation
}

/// The table's generation and the `Once` rows kept for the household at `key`.
pub(super) fn once_rows_at(key: &Path) -> (u64, Vec<Row>) {
    let t = once_table();
    (t.generation, t.rows.iter().filter(|(k, _)| k == key).map(|(_, r)| r.clone()).collect())
}

/// Keep a verified `Once` grant (called under the writers' lock by [`HouseholdStore::add_record`]).
pub(super) fn keep_once(key: &Path, row: Row) {
    let mut t = once_table();
    t.rows.push((key.to_path_buf(), row));
    t.generation += 1;
}

/// The game closes: every `Once` grant ends. Nothing is written.
pub fn end_once_grants() {
    let mut t = once_table();
    t.rows.clear();
    t.generation += 1;
}

/// [`end_once_grants`] for one household only (a test's profile; tests share the process).
#[cfg(test)]
pub(crate) fn end_once_grants_at(paths: &AdminPaths) {
    let mut t = once_table();
    t.rows.retain(|(k, _)| *k != paths.grants);
    t.generation += 1;
}
