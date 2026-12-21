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

    /// [`Notice::message`] with the sentence naming what takes the space, after the existing ones.
    pub(crate) fn message_with(self, parts: Option<Breakdown>) -> String {
        let mut text = self.message();
        if let Some(parts) = parts {
            text.push(' ');
            text.push_str(&parts.sentence());
        }
        text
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

/// The big parts of a `world.dat`, in plain words, for the one sentence a Near or Full notice
/// adds (Spec 02 §8.4 "What is taking the space").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Containers,
    Plans,
    Belongings,
    BuildingRecords,
    Settlements,
    Creatures,
    Workshop,
    Other,
}

impl Part {
    const ALL: [Part; 8] = [
        Part::Containers,
        Part::Plans,
        Part::Belongings,
        Part::BuildingRecords,
        Part::Settlements,
        Part::Creatures,
        Part::Workshop,
        Part::Other,
    ];

    fn words(self) -> &'static str {
        match self {
            Part::Containers => "chests and other containers",
            Part::Plans => "Plans",
            Part::Belongings => "what players carry and have left behind",
            Part::BuildingRecords => "records of who built what",
            Part::Settlements => "villages and places",
            Part::Creatures => "animals and carts",
            Part::Workshop => "workshop and showcase pieces",
            Part::Other => "other world records",
        }
    }
}

/// The two largest parts of one save, biggest first, with their encoded bytes and the whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Breakdown {
    first: (Part, u64),
    second: Option<(Part, u64)>,
    total: u64,
}

fn mb(bytes: u64) -> String {
    let m = bytes as f64 / MIB as f64;
    if m >= 10.0 { format!("{} MB", m.round() as u64) } else { format!("{m:.1} MB") }
}

impl Breakdown {
    /// Measure each field's encoded length. This is the only per-field work and it runs only
    /// when a save is Near the bound or past it, never on an ordinary save. `total` is the
    /// length of the bytes already encoded; what no listed field accounts for is "other".
    pub(crate) fn measure(save: &crate::save::WorldSave, total: u64) -> Self {
        #[cfg(test)]
        MEASURES.with(|c| c.set(c.get() + 1));
        fn n<T: serde::Serialize + ?Sized>(v: &T) -> u64 {
            bincode::serialized_size(v).unwrap_or(0)
        }
        let s = save;
        let mut sizes = [0u64; 8];
        let mut add = |part: Part, bytes: u64| sizes[part as usize] += bytes;
        add(Part::Containers, n(&s.chests) + n(&s.furnaces) + n(&s.dispensers) + n(&s.hives)
            + n(&s.drying_racks) + n(&s.composters) + n(&s.item_frames) + n(&s.vendors) + n(&s.tip_jars));
        add(Part::Plans, n(&s.latent_prints) + n(&s.construction_anchors) + n(&s.architect_plaques)
            + n(&s.plan_keep) + n(&s.plan_makers) + n(&s.plan_marks) + n(&s.library_shelves) + n(&s.plan_builds));
        add(Part::Belongings, n(&s.players) + n(&s.inventory) + n(&s.player_offhands) + n(&s.graves)
            + n(&s.local_personal));
        add(Part::BuildingRecords, n(&s.block_meta) + n(&s.crop_clocks) + n(&s.block_authors) + n(&s.region_use)
            + n(&s.plot_succession) + n(&s.power_devices) + n(&s.signs) + n(&s.sign_writers));
        add(Part::Settlements, n(&s.village_anchors) + n(&s.populated_villages) + n(&s.village_bells)
            + n(&s.brigand_hideouts) + n(&s.places) + n(&s.works) + n(&s.gates) + n(&s.site_boards)
            + n(&s.plots) + n(&s.market_hubs) + n(&s.auctions));
        add(Part::Creatures, n(&s.carts) + n(&s.saved_mobs));
        add(Part::Workshop, n(&s.workshop) + n(&s.exhibits) + n(&s.rigs) + n(&s.rig_clips)
            + n(&s.face_overlays) + n(&s.face_blueprints) + n(&s.face_blueprint_blanks));
        let listed: u64 = sizes.iter().sum();
        sizes[Part::Other as usize] = total.saturating_sub(listed);
        let mut ranked: Vec<(Part, u64)> = Part::ALL.iter().map(|&p| (p, sizes[p as usize])).filter(|&(_, b)| b > 0).collect();
        ranked.sort_by_key(|r| std::cmp::Reverse(r.1));
        Self {
            first: ranked.first().copied().unwrap_or((Part::Other, total)),
            second: ranked.get(1).copied(),
            total,
        }
    }

    /// One plain sentence. It states sizes and tells the player to remove nothing in particular.
    pub(crate) fn sentence(self) -> String {
        let share = self.first.1 + self.second.map_or(0, |(_, b)| b);
        let opening = if share * 2 >= self.total { "Most of it is" } else { "The biggest parts are" };
        match self.second {
            Some((part, bytes)) => format!(
                "{opening} {} ({}) and {} ({}).",
                self.first.0.words(), mb(self.first.1), part.words(), mb(bytes)
            ),
            None => format!("{opening} {} ({}).", self.first.0.words(), mb(self.first.1)),
        }
    }
}

/// The breakdowns of the most recent encodes (at most 8: a host keeps two worlds) that were Near the bound or past it, kept with the
/// length of those bytes so a notice only uses the breakdown of the save it is about.
static LAST_NEAR: std::sync::Mutex<Vec<(u64, Breakdown)>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
thread_local! {
    /// How many times a breakdown was measured on this thread (tests assert it stays 0 on an ordinary save).
    pub(crate) static MEASURES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Called by the one encoder with the save and the exact bytes it made. Free below 90% of the
/// bound: one comparison.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn note_encoded(save: &crate::save::WorldSave, len: u64) {
    let cap = limit();
    if len < cap - cap / 10 {
        return;
    }
    let found = Breakdown::measure(save, len);
    if let Ok(mut last) = LAST_NEAR.lock() {
        if last.len() >= 8 {
            last.remove(0);
        }
        last.push((len, found));
    }
}

/// The breakdown for a save of exactly `len` bytes, if it was Near or past the bound.
pub(crate) fn parts_for(len: u64) -> Option<Breakdown> {
    LAST_NEAR.lock().ok()?.iter().rev().find(|(l, _)| *l == len).map(|&(_, b)| b)
}

/// The breakdown of the latest save that was past the bound (a refusal).
pub(crate) fn parts_for_refusal() -> Option<Breakdown> {
    let cap = limit();
    LAST_NEAR.lock().ok()?.iter().rev().find(|(l, _)| *l > cap).map(|&(_, b)| b)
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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod breakdown_tests {
    use super::*;
    use crate::save::{SavedChest, WorldSave};

    fn empty() -> WorldSave {
        crate::save::build_world_save(&crate::world::World::new(), &[crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.5, 64.0, 0.5), 1.0)], 1, &[], &[], None, None).unwrap()
    }

    fn chests(save: &mut WorldSave) {
        save.chests = (0..4000)
            .map(|i| SavedChest { x: i, y: 64, z: 0, data: crate::chest::ChestData::default() })
            .collect();
    }

    #[test]
    fn names_the_two_largest_parts_in_plain_words() {
        let mut save = empty();
        let base = crate::save_format::encode_world_save(&save).unwrap().len() as u64;
        chests(&mut save);
        let total = crate::save_format::encode_world_save(&save).unwrap().len() as u64;
        assert!(total > base);
        let found = Breakdown::measure(&save, total);
        assert_eq!(found.first.0, Part::Containers);
        let text = found.sentence();
        assert!(text.starts_with("Most of it is chests and other containers ("), "{text}");
        assert!(text.ends_with(").") && text.contains(" MB") && text.contains(" and "), "{text}");
        for jargon in ["chests:", "block_meta", "delete", "remove"] {
            assert!(!text.contains(jargon), "{text}");
        }
    }

    #[test]
    fn near_and_full_both_carry_the_sentence_after_the_old_text() {
        let mut save = empty();
        chests(&mut save);
        let len = crate::save_format::with_world_dat_cap(1, || crate::save_format::encode_world_save(&save).unwrap().len() as u64);
        let parts = parts_for(len).expect("kept for the save it described");
        let near = Notice::Near { left: 5, cap: len };
        let old = near.message();
        let with = near.message_with(Some(parts));
        assert!(with.starts_with(&old) && with.len() > old.len() && with.ends_with(&parts.sentence()));
        assert_eq!(near.message_with(None), old);
        let full = Notice::refused(&[]);
        assert!(full.message_with(Some(parts)).starts_with(&full.message()));
        assert!(
            crate::save_format::with_world_dat_cap(1, parts_for_refusal).is_some(),
            "over a cap of 1 it is a refusal's breakdown"
        );
        assert_eq!(parts_for(len + 123_456_789), None, "another save's length never borrows it");
    }

    #[test]
    fn an_ordinary_save_measures_nothing() {
        let save = empty();
        MEASURES.with(|c| c.set(0));
        crate::save_format::encode_world_save(&save).unwrap();
        assert_eq!(MEASURES.with(|c| c.get()), 0);
        crate::save_format::with_world_dat_cap(1, || crate::save_format::encode_world_save(&save).unwrap());
        assert_eq!(MEASURES.with(|c| c.get()), 1);
    }
}
