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
}
