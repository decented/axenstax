//! Local size warnings for the record each platform actually reads (Spec 02 §8.4).
//! A completed write already knows the length. Looking at a world folder or
//! at compressed browser storage would measure a different limit.

use crate::{item::Item, player_slot::PlayerSlot};

const MIB: u64 = 1024 * 1024;

pub(crate) fn amount(bytes: u64) -> String {
    if bytes == 1 {
        "1 byte".into()
    } else if bytes < MIB {
        format!("{bytes} bytes")
    } else if bytes.is_multiple_of(MIB) {
        format!("{} MiB", bytes / MIB)
    } else {
        // Round down. Never promise more space than remains.
        format!("{}.{} MiB", bytes / MIB, bytes % MIB * 10 / MIB)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn limit() -> u64 {
    crate::save_format::world_dat_cap() as u64
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn limit() -> u64 {
    crate::save::MAX_IMPORT_DECOMPRESSED_BYTES
}

pub(crate) fn size_refusal(why: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        why.starts_with(crate::save_format::TOO_BIG_TO_SAVE)
    }
    #[cfg(target_arch = "wasm32")]
    {
        why.starts_with(crate::world_archive::PACK_SIZE_REFUSAL_LEAD)
    }
}

/// What a save leaves free on top of the bytes it counts: temporary names, directory blocks and a little for
/// whatever else is writing to the same disk.
#[cfg(not(target_arch = "wasm32"))]
const FREE_MARGIN: u64 = MIB;

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    /// `Some(x)` makes [`free_bytes`] answer `x` on this thread (`None` inside: the probe failed).
    static FREE_FOR_TESTS: std::cell::Cell<Option<Option<u64>>> = const { std::cell::Cell::new(None) };
}

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    /// What the last free-space check on this thread asked for, margin included (it asks only when the probe read).
    static LAST_NEED: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// The bytes the last free-space check on this thread wanted free, margin included.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn last_need() -> Option<u64> {
    LAST_NEED.with(|c| c.get())
}

/// Test hook: run `body` with the free space the save sees fixed at `free` on this thread
/// (`None`: the probe fails), so a test can fill a disk without filling one.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn with_free_bytes<T>(free: Option<u64>, body: impl FnOnce() -> T) -> T {
    struct Reset(Option<Option<u64>>);
    impl Drop for Reset {
        fn drop(&mut self) {
            FREE_FOR_TESTS.with(|c| c.set(self.0));
        }
    }
    let _reset = Reset(FREE_FOR_TESTS.with(|c| c.replace(Some(free))));
    body()
}

/// What a filesystem's `statvfs` figures say a normal user can still write, or `None` when they say nothing
/// useful: a network or FUSE mount that reports no fragment size, no blocks or none available is not shown to be
/// full, so it is never taken for full (the journal protects a save that then fails).
#[cfg(all(unix, not(target_arch = "wasm32")))]
pub(crate) fn usable(unit: u64, blocks: u64, available: u64) -> Option<u64> {
    if unit == 0 || blocks == 0 || available == 0 {
        return None;
    }
    Some(available.saturating_mul(unit))
}

/// Bytes a normal user can still write on the filesystem holding `path`, or `None` when that cannot be read.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn free_bytes(path: &std::path::Path) -> Option<u64> {
    #[cfg(test)]
    if let Some(fixed) = FREE_FOR_TESTS.with(|c| c.get()) {
        return fixed;
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
        // SAFETY: `c_path` is a valid NUL-terminated string that outlives the call, and `stats` is a plain
        // C struct the call fills in; it is read only when the call reports success.
        let stats = unsafe {
            let mut stats: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(c_path.as_ptr(), &mut stats) != 0 {
                return None;
            }
            stats
        };
        // The field types differ by platform (u32 on some, u64 on Linux), so the conversion is not useless everywhere.
        #[allow(clippy::useless_conversion)]
        let (unit, blocks, available) = (u64::from(stats.f_frsize), u64::from(stats.f_blocks), u64::from(stats.f_bavail));
        usable(unit, blocks, available)
    }
    #[cfg(not(unix))]
    {
        // BRIDGE: a free-space probe for this platform: replace when a save is seen to fail here for want of room.
        let _ = path;
        None
    }
}

/// The free-disk preflight (Spec 02 §8.4): refuse a save, before it changes anything, when the disk holding
/// `dir` has less free than the `need` bytes it is about to write and back up, plus a small margin. A probe
/// that cannot be read never blocks a save. The refusal reads as the operating system's own "No space left on
/// device", so it is told as a full disk ([`crate::save_failure::Cause::DiskFull`]).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn check_free_space(dir: &std::path::Path, need: u64) -> Result<(), String> {
    let Some(free) = free_bytes(dir) else { return Ok(()) };
    let need = need.saturating_add(FREE_MARGIN);
    #[cfg(test)]
    LAST_NEED.with(|c| c.set(Some(need)));
    if free >= need {
        return Ok(());
    }
    Err(format!(
        "No space left on device: {} is free where the world is saved and this save needs {}. Nothing was written{}",
        amount(free),
        amount(need),
        crate::save_failure::Cause::DISK_FULL_TAG
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Notice {
    Near {
        left: u64,
        cap: u64,
    },
    Full {
        suggestion: Option<(&'static str, usize)>,
    },
}

impl Notice {
    /// At least 90% used, inclusive of an exact fit. A failed commit must
    /// never get a success notice, even if its encoding fitted.
    pub(crate) fn committed(used: u64, cap: u64) -> Option<Self> {
        let left = cap.checked_sub(used)?;
        (left <= cap / 10).then_some(Self::Near { left, cap })
    }

    pub(crate) fn refused(players: &[PlayerSlot]) -> Self {
        Self::Full {
            suggestion: offhand_candidate(players),
        }
    }

    /// The player may already have acted on the last warning. Never keep
    /// directing them to a slot that's now empty or holds something else.
    pub(crate) fn pause_message(self, players: &[PlayerSlot]) -> String {
        if let Self::Full {
            suggestion: Some((kind, index)),
        } = self
        {
            let still_there = players.first().is_some_and(|p| {
                p.offhand.is_none()
                    && p.inventory.slot(index).is_some_and(|s| {
                        matches!(
                            (&s.item, kind),
                            (Item::Plan(_), "Plan") | (Item::Book(_), "book")
                        )
                    })
            });
            if !still_there {
                return "The previous save was too large. Try saving again before leaving.".into();
            }
        }
        self.message()
    }

    pub(crate) fn message(self) -> String {
        match self {
            Self::Full { .. } => format!("Save too large. {}", self.advice()),
            Self::Near { .. } => self.advice(),
        }
    }

    pub(crate) fn advice(self) -> String {
        match self {
            Self::Near { left, cap } => {
                let what = if cfg!(target_arch = "wasm32") { "archive" } else { "world data" };
                format!(
                    "Saved near the {} {what} limit. {} left. Save after small changes.",
                    amount(cap), amount(left)
                )
            }
            Self::Full { suggestion: Some((item, index)) } => {
                let slot = if index < 9 {
                    format!("hotbar slot {}", index + 1)
                } else {
                    format!("bag row {}, slot {}", index / 9, index % 9 + 1)
                };
                format!(
                    "Moving the {item} from {slot} to your empty off-hand may free space. Try saving again."
                )
            }
            Self::Full { suggestion: None } => {
                "Keep this world open. If you can safely reverse a recent addition, try saving again. Quitting loses unsaved changes.".into()
            }
        }
    }
}

/// The first player's pack is stored twice for legacy readers. The off-hand
/// is stored once. Only at refusal, size the candidate payloads to point to
/// one real item. Never move it, inspect names or estimate a new whole save.
fn offhand_candidate(players: &[PlayerSlot]) -> Option<(&'static str, usize)> {
    let player = players.first()?;
    if player.offhand.is_some() {
        return None;
    }
    // A previously absent off-hand vector adds a length and a slot tag
    // per seat. A web archive also pads world.dat to a 512-byte boundary.
    let overhead =
        8 + 4 * players.len() as u64 + if cfg!(target_arch = "wasm32") { 511 } else { 0 };
    player
        .inventory
        .slots_iter()
        .enumerate()
        .filter_map(|(index, stack)| {
            if player.inventory.is_locked(index) {
                return None;
            }
            let (kind, bytes) = match &stack?.item {
                Item::Plan(plan) => ("Plan", bincode::serialized_size(plan).ok()?),
                Item::Book(book) => ("book", bincode::serialized_size(book).ok()?),
                _ => return None,
            };
            (bytes > overhead).then_some((bytes, kind, index))
        })
        .max_by_key(|(bytes, _, _)| *bytes)
        .map(|(_, kind, index)| (kind, index))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warning_uses_the_inclusive_reader_limit_and_rounds_down() {
        for cap in [101, 64 * MIB, crate::save::MAX_IMPORT_DECOMPRESSED_BYTES] {
            let first = cap - cap / 10;
            assert_eq!(Notice::committed(first - 1, cap), None);
            assert_eq!(
                Notice::committed(first, cap),
                Some(Notice::Near {
                    left: cap / 10,
                    cap
                })
            );
            assert!(
                Notice::committed(cap - 1, cap)
                    .unwrap()
                    .message()
                    .contains("1 byte left")
            );
            assert!(
                Notice::committed(cap, cap)
                    .unwrap()
                    .message()
                    .contains("0 bytes left")
            );
            assert_eq!(Notice::committed(cap + 1, cap), None);
        }
        assert_eq!(amount(2 * MIB - 1), "1.9 MiB");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_free_space_check_counts_the_margin_and_never_blocks_on_a_failed_probe() {
        let dir = std::path::Path::new(".");
        let need = 10 * MIB;
        assert!(with_free_bytes(Some(need + FREE_MARGIN), || check_free_space(dir, need)).is_ok());
        let why = with_free_bytes(Some(need + FREE_MARGIN - 1), || check_free_space(dir, need)).unwrap_err();
        assert!(why.starts_with("No space left on device"), "{why}");
        assert_eq!(crate::save_failure::Cause::of(&why), crate::save_failure::Cause::DiskFull);
        assert!(with_free_bytes(None, || check_free_space(dir, u64::MAX)).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_filesystem_that_reports_nothing_useful_is_never_taken_for_full() {
        assert_eq!(usable(4096, 100, 10), Some(40960));
        assert_eq!(usable(0, 100, 10), None);
        assert_eq!(usable(4096, 0, 10), None);
        assert_eq!(usable(4096, 100, 0), None);
        assert_eq!(usable(u64::MAX, 100, 10), Some(u64::MAX));
    }

    #[cfg(unix)]
    #[test]
    fn the_real_probe_reads_this_disk() {
        let dir = std::env::temp_dir();
        assert!(free_bytes(&dir).is_some());
        assert!(free_bytes(std::path::Path::new("/no/such/place/here")).is_none());
    }
}
