//! `world.dat` format-version footer (gap-audit T1-7, Spec 02 §8.4).
//!
//! `world.dat` is positional bincode 1 (`save::WorldSave`), and `WorldSave` only
//! ever APPENDS a field. Before this footer existed, a build reading a save from a
//! NEWER build decoded the fields it knew and ignored the rest — then a re-save
//! silently dropped the newer fields (an AppImage rollback lost data).
//!
//! Every `world.dat` is now written as
//!
//! ```text
//! bincode(WorldSave) || SAVE_FORMAT_VERSION: u32 LE || SAVE_FOOTER_MAGIC (8 bytes)
//! ```
//!
//! A FOOTER, not a header, because builds from before the footer already ignore
//! unknown trailing bytes: they keep opening new saves exactly as before (no
//! worse), while every build from now on can read the version and refuse a save
//! it does not understand. A header would have made every new save unreadable to
//! the builds already shipped.
//!
//! Reading (`save::read_world_save`): no footer → the legacy footer-less path,
//! unchanged; footer with a version ≤ ours → strip it and decode as before;
//! version > ours → [`WorldSaveError::NewerVersion`], and nothing writes to that
//! world (the write paths check the file on disk first, see
//! `save::refuse_write_over_newer_save`).

use std::fmt;

use crate::save::WorldSave;

/// Positional `WorldSave` fields this build reads and writes. Pinned by the
/// `world_save_field_count_tripwire` test against serde's own field list, so
/// appending a `WorldSave` field fails the test until this is bumped — which bumps
/// [`SAVE_FORMAT_VERSION`] with it.
pub const WORLD_SAVE_FIELD_COUNT: u32 = 72;

/// Bump by hand for incompatible changes invisible to the field-count tripwire.
/// These include nested fields, variants, retypes and new ids that older builds
/// would discard on restore. Only ever increases.
///
/// 4 (building variants, block ids 320..=372): a block id the build does not
/// know reads back as AIR (`BlockRegistry::get`), so an older build opening a
/// world with a spruce stair in it would show a hole and save the hole back.
/// The version moves with the first new block id, for EVERY world this build
/// writes (whether or not it holds a new block), so old builds take their
/// existing "needs a newer version" refusal instead.
///
/// 5 (living world S3, block ids 373..=375: Feast Table, Feast Marker, Commons
/// Stone): the same reason as 4. Moves the version for every world this build
/// writes, so builds before it refuse a world instead of reading a table or a
/// Commons Stone as AIR and saving the hole back. No `WorldSave` field was added.
///
/// 6 (living world Tier 2 S3, block id 376: the Worn Path): the same reason
/// again. Together with the appended `region_use` field (58) this makes the
/// footer 64, not 63: field and revision both moved.
///
/// 7 (living world Tier 2 S8, block id 377: the Blighted Crop): the same reason
/// as 4, 5 and 6. No `WorldSave` field was added (the crop kind rides the existing
/// `block_meta`), so the footer is 66 = 59 fields + revision 7.
///
/// 8 (living world Tier 2 S6, block id 378: the Commons Shelf): the same reason
/// again. No `WorldSave` field was added (a shelf's contents ride the existing
/// block entities and its fill the existing `block_meta`), so the footer is
/// 68 = 60 fields + revision 8.
///
/// Revision 8 also covers living world Tier 2 S7 (block id 379: the Site Board). With its
/// appended `site_boards` field (61) the footer is 69 = 61 fields + revision 8; S6 and S7
/// were integrated into the one revision 8 (the Commons Shelf at 378, the Site Board at 379).
///
/// 9 (off-hand plan slice 4, block id 380: the hand lantern): the same reason again. No
/// `WorldSave` field was added (a lantern's hanging bit rides the existing `block_meta`),
/// so the footer is 72 = 63 fields + revision 9. The off-hand release's shield
/// (`ToolType::Shield`, an appended variant inside the nested item save) lands in the same
/// revision 9: one bump for the one release, never two.
///
/// Tier 3 S1's appended `places` field (64) moves the field count to 64, so a footer with
/// revision 9 is 73 = 64 fields + 9. The revision did not move for the field (no block id).
///
/// 10 (Tier 3 S1 dev, block id 381: the Hearth): the same reason again. No further `WorldSave`
/// field was added (the Place table is field 64, one field for the whole slice), so the footer
/// is 74 = 64 fields + revision 10.
///
/// 11 (Tier 3 S3, block ids 382 and 383: the Sawmill and the Stone Mill): the same reason again.
/// No `WorldSave` field was added (the machine records ride in field 64, which S1 wrote whole),
/// and `PowerDeviceKind` only gained appended variants, so the footer is 75 = 64 fields +
/// revision 11.
///
/// 12 (Tier 3 S5, block id 384: the Bloomery): the same reason again. No `WorldSave` field was
/// added (its burn time rides the power device's existing `fuel`, field 41, and its timer and stamp
/// the machine record in field 64, kind 2), and `PowerDeviceKind` only gained an appended variant
/// (tag 17), so the footer is 76 = 64 fields + revision 12.
///
/// Main's 0.2.42 also took revision 10 (block id 385: Cobbled Deepslate, with ids 381..=384
/// registered as stand-ins held for Tier 3), with 63 fields, so main's footer 73 is 63 fields +
/// revision 10: the same footer number as Tier 3 S1's dev 73 (64 fields + revision 9). The table
/// lists both counts for 73. No released build wrote Tier 3's 73 to 77.
///
/// 13 (main 0.2.42 merged into Tier 3: Cobbled Deepslate 385 beside Tier 3's real blocks
/// 381..=384): the same reason again. No `WorldSave` field was added, so the footer is 78 = 65
/// fields + revision 13, above every footer either branch wrote.
///
/// 14 (Tier 3 S11, T1 and T2: the maker's mark key): a nested change, not a block id. A `PlanData` of version
/// 2 (`plan::MARKED_PLAN_VERSION`) carries a trailing `mark`, and a plaque row's credit tag gained the values
/// 2 and 3 (a mark follows), so an older build could not decode a marked Plan in a bag, chest, grave, the
/// keep or `plan_store`, nor a marked plaque row. Every older body still decodes and re-encodes byte for byte
/// (`plan_codec`): a version-1 Plan has no mark field and an unmarked plaque row keeps tags 0 and 1. S11's
/// two Plan tables (`plan_makers` 66, `plan_marks` 67) joined the same unreleased revision, so the footer is
/// 81 = 67 fields + revision 14.
///
/// 15 (Tier 3 S12a, block ids 386 and 387: the Gate Arch and the Signal Lamp): the same reason as 4. With
/// the appended `gates` field (68, each arch's line), one field and one revision for the whole slice, the
/// footer is 83 = 68 fields + revision 15.
///
/// 16 (Tier 3 S8a, block id 388: the Gas Works): the same reason as 12. No `WorldSave` field was added
/// (its burn time rides the power device's existing `fuel`, field 41, and its timer and stamp the machine
/// record in field 64, kind 3, which the saved table admitted from S1), and `PowerDeviceKind` only gained
/// an appended variant (`GasWorks`, tag 18), so the footer is 84 = 68 fields + revision 16. The same
/// revision carries Tier 3 S8g-1's Grappling Hook (`ToolType::GrapplingHook`, an appended variant inside
/// the nested item save, which a footer-83 reader cannot decode); the rope is body state and never saved.
///
/// 17 (Tier 3 S9, block ids 389 to 392: the Foundation Stone, the Keystone, the Work Plaque and the Ribbon):
/// the same reason as 4. With the appended `works` field (69, the Great Works), one field and one revision for
/// the slice, the footer is 86 = 69 fields + revision 17 (footer 85 was written by none).
///
/// 18 (Tier 3 S8b P1, the blimp): an appended pet row (`SavedTamedPetData::Blimp { gas }`) and material id
/// 169 (the Blimp Envelope), which an older reader cannot decode (precedent: revision 16, the hook). No new
/// field: the footer is 87 = 69 fields + revision 18.
///
/// 19 (two unreleased lanes, one revision): Plans carry block state, a nested change as 14 was: a
/// `PlanData` of version 3 (`plan::META_PLAN_VERSION`) appends one state byte per cell after its mark
/// (`plan_codec`), so an older build could not decode a Plan with stairs or a door in a bag, chest, grave,
/// the keep or `plan_store` (every older body still decodes and re-encodes byte for byte; a Plan with no
/// state keeps its version). And Tier 3 books: an appended item save row (`SavedSlot::Book`, a Book and
/// Quill or a Written Book) and material id 170 (the Book), which an older reader cannot decode
/// (precedent: revision 18), with the appended `sign_writers` field (70, who wrote each sign). The
/// footer is 89 = 70 fields + revision 19. Footer 88 (69 fields + revision 19) was written only by the
/// block-state lane's unreleased commits, before the books joined it; it is kept, as every footer a
/// commit wrote is.
///
/// 20 (Great Work ids 4, the Aqueduct, and 3, the Library, which joined it before any release). The encoding of field 69 stays the same
/// but for one appended key, a sofa seat (`works::state::WorkKey::Seat`), so every older row reads as it did. A
/// format-89 keeper would reject the unknown id in `works::state::validate`,
/// start with an empty Works table and save it back, losing even known Works.
/// Protect every new write with footer 90 or later, including autosaves and archives.
/// The Libraries' shelves (Spec W §3.7a) then joined the same unreleased revision with an appended field, 71
/// (`library_shelves`), and an appended `PlanLicense` value (`LibraryCopy`, on a copy taken from a shelf) that an
/// older reader cannot decode. The footer is the field count plus the revision, so it is 91 = 71 fields +
/// revision 20. Footer 90 was written only by unreleased commits and is kept, as every footer a commit wrote is.
/// Footer 92 adds crop clocks to WorldSave (field 72) and Scythe to ToolType.
/// As with LibraryCopy, the appended field already forces older readers to
/// refuse before decoding inventories or containers, even without a scythe.
pub const SAVE_LAYOUT_REVISION: u32 = 20;

/// The `world.dat` format version this build writes, and the newest it opens.
/// Monotonic: both terms only ever increase.
pub const SAVE_FORMAT_VERSION: u32 = WORLD_SAVE_FIELD_COUNT + SAVE_LAYOUT_REVISION;

/// Which positional `WorldSave` field counts a footer version was ever written
/// with, for every footer the strict current-snapshot check covers (>= 53).
///
/// A footer is `WORLD_SAVE_FIELD_COUNT + SAVE_LAYOUT_REVISION`, so one footer
/// number can come from more than one field count (58 was written by two branches
/// with different splits), and a build that appends a field leaves every older
/// footer's saves one field short. `save::read_world_save_reporting` accepts a
/// body iff the fields it actually carries are in this list for its footer and its
/// bytes are exactly those fields' encoding. Regression: a world saved on footer
/// 57 or 58 was refused on the terrain build, which re-encoded the missing
/// `worldgen_version` and found one byte too many.
///
/// Derived from `git log -p main -- game/engine/src/save_format.rs` plus the
/// `WorldSave` field list at each commit (`WORLD_SAVE_FIELD_COUNT` = fields,
/// `SAVE_LAYOUT_REVISION` = revision; footer = their sum):
///
/// | footer | fields | revision | source commit(s)                                  | last field        |
/// |--------|--------|----------|---------------------------------------------------|-------------------|
/// | 53     | 53     | 0        | 91d489f7 (personal continuation)                  | `local_personal`  |
/// | 54     | 52     | 2        | ab03ee65 (D2c-2 WIP; never compiled, kept to be safe) | `rig_clips`   |
/// | 55     | 53     | 2        | 11be0aac (handover merge)                         | `local_personal`  |
/// | 57     | 54     | 3        | 84ff0c1a (common progression)                     | `quest_world`     |
/// | 58     | 55     | 3        | c31080c1 (y 255 + terrain generator record)       | `worldgen_version`|
/// | 58     | 54     | 4        | fbf2fd87 (building variants, block ids)           | `quest_world`     |
/// | 59     | 55     | 4        | ed9678f7 (merge of the two)                       | `worldgen_version`|
/// | 60     | 56     | 4        | Keep slice 2a (the authority clock)               | `authority_clock` |
/// | 61     | 56     | 5        | living world S3 (block ids 373..=375)             | `authority_clock` |
/// | 62     | 57     | 5        | living world Tier 2 S2 (block authorship)         | `block_authors`   |
/// | 64     | 58     | 6        | living world Tier 2 S3 (use record, block 376)    | `region_use`      |
/// | 65     | 59     | 6        | living world Tier 2 S4 (Plan build counts)        | `plan_builds`     |
/// | 66     | 59     | 7        | living world Tier 2 S8 (block 377)                | `plan_builds`     |
/// | 67     | 60     | 7        | living world Tier 2 S5 (last seen and succession) | `plot_succession` |
/// | 68     | 60     | 8        | living world Tier 2 S6 (block 378)               | `plot_succession` |
/// | 69     | 61     | 8        | living world Tier 2 S7 (Site Boards, block 379)   | `site_boards`     |
/// | 70     | 62     | 8        | `/weather clear` hold                             | `weather_clear_until` |
/// | 71     | 63     | 8        | the off-hand slot (0.2.37 branch, before the lantern) | `player_offhands` |
/// | 72     | 63     | 9        | the hand lantern, block 380 (0.2.38 to 0.2.41)    | `player_offhands` |
/// | 73     | 63     | 10       | main 0.2.42, Cobbled Deepslate, block 385         | `player_offhands` |
/// | 73     | 64     | 9        | Tier 3 S1 dev, the Places table (before the Hearth) | `places`        |
/// | 74     | 64     | 10       | Tier 3 S1, the Hearth, block 381                  | `places`          |
/// | 75     | 64     | 11       | Tier 3 S3, the Sawmill and Stone Mill, blocks 382, 383 | `places`  |
/// | 76     | 64     | 12       | Tier 3 S5, the Bloomery, block 384                | `places`          |
/// | 77     | 65     | 12       | Tier 3 S6a, the keep                              | `plan_keep`       |
/// | 78     | 65     | 13       | main 0.2.42 merged into Tier 3                    | `plan_keep`       |
/// | 79     | 65     | 14       | Tier 3 S11 H1a only, the mark key on a Plan and a plaque | `plan_keep` |
/// | 81     | 67     | 14       | Tier 3 S11, the mark key on a Plan and a plaque, the two Plan tables | `plan_marks` |
/// | 83     | 68     | 15       | Tier 3 S12a, the Gate Arch and Signal Lamp (blocks 386, 387), the lines | `gates` |
/// | 84     | 68     | 16       | Tier 3 S8a, the Gas Works (block 388), and S8g-1's Grappling Hook (tool variant) | `gates` |
/// | 86     | 69     | 17       | Tier 3 S9, the Great Works (blocks 389 to 392)    | `works`           |
/// | 87     | 69     | 18       | Tier 3 S8b, the blimp pet row and the Blimp Envelope | `works` |
/// | 88     | 69     | 19       | Plans carry block state, written only by that lane's unreleased commits | `works` |
/// | 89     | 70     | 19       | Plans carry block state and Tier 3 books (the Book item rows, the sign writers) | `sign_writers` |
/// | 90     | 70     | 20       | Aqueduct and Library (Great Work ids 4 and 3 in field 69), unreleased commits only | `sign_writers` |
/// | 91     | 71     | 20       | the Libraries' shelves, and the Library copy of a Plan | `library_shelves` |
/// | 92     | 72     | 20       | Crop clocks and wooden and iron scythes, tool index 15 | `crop_clocks` |
///
/// (No commit wrote footer 63: S3 moved the field count and the layout revision together. Footer 79, 65
/// fields and revision 14, was written only by S11's own unreleased first step (H1a, 11c12531); it is kept,
/// as every footer a commit wrote is (S11b, S11-10, ruling R8). Footer 80 was written by none: S11's two
/// tables, fields 66 and 67, joined the same unreleased revision. Footer 82 was written by none: S12a's
/// field 68 and revision 15 moved together. Footer 85 was written by none: S9's field 69 and revision 17 moved
/// together. Footer 88, 69 fields and revision 19, was written only by the block-state lane's unreleased commits, before the books' field 70 joined the same revision; it is kept.)
///
/// Footers 52 and below are not strictly checked. Sorted by footer, ascending.
/// The newest entry is written as literals on purpose: bumping
/// [`WORLD_SAVE_FIELD_COUNT`] or [`SAVE_LAYOUT_REVISION`] fails
/// `footer_table_tripwire_newest_entry_is_this_build` until a row for the new
/// version is added, so an append can't skip the table.
pub const FOOTER_FIELD_COUNTS: &[(u32, &[u32])] = &[
    (53, &[53]),
    (54, &[52]),
    (55, &[53]),
    (57, &[54]),
    (58, &[54, 55]),
    (59, &[55]),
    (60, &[56]),
    (61, &[56]),
    (62, &[57]),
    (64, &[58]),
    (65, &[59]),
    (66, &[59]),
    (67, &[60]),
    (68, &[60]),
    (69, &[61]),
    (70, &[62]),
    (71, &[63]),
    (72, &[63]),
    (73, &[63, 64]),
    (74, &[64]),
    (75, &[64]),
    (76, &[64]),
    (77, &[65]),
    (78, &[65]),
    (79, &[65]),
    (81, &[67]),
    (83, &[68]),
    (84, &[68]),
    (86, &[69]),
    (87, &[69]),
    (88, &[69]),
    (89, &[70]),
    (90, &[70]),
    (91, &[71]),
    (92, &[72]),
];

/// The field counts a footer `version` was written with (empty for a footer the
/// table does not know, which the strict check refuses).
pub fn allowed_field_counts(version: u32) -> &'static [u32] {
    FOOTER_FIELD_COUNTS
        .iter()
        .find(|(v, _)| *v == version)
        .map_or(&[], |(_, counts)| *counts)
}

/// Last 8 bytes of every footer-bearing `world.dat`. The `v1` names this footer
/// layout, not the save format (that is the `u32` before it).
pub const SAVE_FOOTER_MAGIC: [u8; 8] = *b"AXSAVEv1";

/// `u32` version + magic.
pub const SAVE_FOOTER_LEN: usize = 4 + SAVE_FOOTER_MAGIC.len();

/// What the lobby shows for a world it refuses to open. UK English.
pub const NEWER_WORLD_MESSAGE: &str =
    "This world was saved by a newer version of Axe'n'Stax. Update the game to open it.";

/// Start of the lobby notice for a world that is on disk but failed to load
/// (Spec 02 §8.4, load-failure rule). See [`unopenable_message`].
pub const UNOPENABLE_PREFIX: &str = "This world couldn't be opened: ";

/// The lobby notice for a world that is on disk but failed to load: it is never
/// replaced by a freshly generated world, and nothing was written to it. `reason`
/// is a short, file-naming cause ("world.dat can't be read (…)"). Idempotent, and
/// a newer-version refusal keeps its own wording.
pub fn unopenable_message(reason: &str) -> String {
    if is_newer_world_error(reason) {
        return NEWER_WORLD_MESSAGE.to_string();
    }
    if is_too_big_to_open(reason) {
        return TOO_BIG_TO_OPEN.to_string();
    }
    if reason.starts_with(UNOPENABLE_PREFIX) {
        return reason.to_string();
    }
    format!("{UNOPENABLE_PREFIX}{}. Nothing was changed.", reason.trim_end_matches('.'))
}

/// Why a `world.dat` byte stream could not be turned into a `WorldSave`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldSaveError {
    /// Written by a newer build in a format this build does not understand.
    /// Refused outright: decoding it would drop the newer state on re-save.
    NewerVersion { found: u32, supported: u32 },
    /// Not a decodable save (damaged, or not a world save at all).
    Undecodable(String),
    /// The file is there but could not be read (an I/O error other than "not
    /// found" — e.g. permissions after a restore). Its version is unknown, so the
    /// world is neither opened nor written (Spec 02 §8.4).
    Unreadable(String),
    /// The world's authority was handed over (a retirement record beside it)
    /// or its handover record can't be read: never opened or written again
    /// (Spec 04 "World handover", D7; CP6 review M-1).
    Retired(&'static str),
    /// Opening it would allocate more than one `world.dat` decode may (`save::WORLD_DECODE_RESIDENT`, the
    /// 2026-12 security review). Not damage: nothing is changed, and a build with a larger budget opens it.
    TooBigToOpen,
}

/// Whether `reason` (a `String` error from an opener) is [`WorldSaveError::TooBigToOpen`]: not damage, so
/// no opener falls back to an older copy or calls it damaged.
pub fn is_too_big_to_open(reason: &str) -> bool {
    reason.contains(TOO_BIG_TO_OPEN)
}

/// What the lobby says for [`WorldSaveError::TooBigToOpen`].
pub const TOO_BIG_TO_OPEN: &str =
    "This world needs more memory to open than this version of the game allows, so it was not opened. Nothing in it was changed.";

impl WorldSaveError {
    pub fn is_newer_version(&self) -> bool {
        matches!(self, Self::NewerVersion { .. })
    }
}

impl fmt::Display for WorldSaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // The player-facing text, exactly: it reaches the lobby banner through
            // the `String` error paths (`load_world`, `unpack_world`).
            Self::NewerVersion { .. } => f.write_str(NEWER_WORLD_MESSAGE),
            Self::Undecodable(why) => f.write_str(why),
            // Player-facing too: it reaches the lobby through `world_open_refusal`.
            Self::Unreadable(why) => f.write_str(&unopenable_message(why)),
            Self::Retired(why) => f.write_str(why),
            Self::TooBigToOpen => f.write_str(TOO_BIG_TO_OPEN),
        }
    }
}

impl std::error::Error for WorldSaveError {}

impl From<WorldSaveError> for String {
    fn from(e: WorldSaveError) -> Self {
        e.to_string()
    }
}

/// Whether an error string that came through a `String` error path (an archive
/// unpack, a load) is the newer-version refusal, which keeps its own wording in
/// the lobby notice ([`unopenable_message`]).
pub fn is_newer_world_error(err: &str) -> bool {
    err.contains(NEWER_WORLD_MESSAGE)
}

/// The footer for `version`.
pub fn footer_bytes(version: u32) -> [u8; SAVE_FOOTER_LEN] {
    let mut out = [0u8; SAVE_FOOTER_LEN];
    out[..4].copy_from_slice(&version.to_le_bytes());
    out[4..].copy_from_slice(&SAVE_FOOTER_MAGIC);
    out
}

/// Encode a `WorldSave` as the bytes of a `world.dat`: bincode payload + footer.
/// The ONE encoder every `world.dat` writer uses (native save, autosave, the
/// dedicated server, and `world_archive::pack_world` for the web, cloud, export,
/// profile bundle and replay paths).
pub fn encode_world_save(save: &WorldSave) -> Result<Vec<u8>, String> {
    let mut out = bincode::serialize(save).map_err(|e| format!("serialize world.dat: {e}"))?;
    out.extend_from_slice(&footer_bytes(SAVE_FORMAT_VERSION));
    // Near the bound or past it (and only then) say what is large, from these very bytes' record.
    #[cfg(not(target_arch = "wasm32"))]
    crate::save_headroom::note_encoded(save, out.len() as u64);
    Ok(out)
}

/// How every refusal by [`check_world_dat_size`] starts, so the client can show it
/// as it is (`world_exit::save_failed_toast`) and the dedicated server can tell it
/// from other failures when it rate-limits its log line.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const TOO_BIG_TO_SAVE: &str = "This world is too big to save";

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    static WORLD_DAT_CAP_FOR_TESTS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Test hook: run `body` with the `world.dat` bound lowered to `cap` on this thread,
/// so a test can make a world "too big" without writing 64 MiB.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn with_world_dat_cap<T>(cap: usize, body: impl FnOnce() -> T) -> T {
    struct Reset(Option<usize>);
    impl Drop for Reset {
        fn drop(&mut self) {
            WORLD_DAT_CAP_FOR_TESTS.with(|c| c.set(self.0));
        }
    }
    let _reset = Reset(WORLD_DAT_CAP_FOR_TESTS.with(|c| c.replace(Some(cap))));
    body()
}

/// The most a `world.dat` may hold: the bound every opener reads it with
/// (`gameplay_attachment`, `gameplay_preparation`, the handover's pack and import),
/// the one constant `handover::checkpoint::WORLD_DATA_BYTES`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn world_dat_cap() -> usize {
    #[cfg(test)]
    if let Some(cap) = WORLD_DAT_CAP_FOR_TESTS.with(|c| c.get()) {
        return cap;
    }
    crate::handover::checkpoint::WORLD_DATA_BYTES
}

/// The save guard (Spec 02 §8.4, the save guard): `encoded` is the exact `world.dat` a writer is
/// about to commit. Past [`world_dat_cap`], or past what the opener's decode budget allows, the save is
/// refused, and every writer calls this BEFORE it deletes or writes a chunk, stages a sidecar or replaces a
/// file, so a refused save leaves the last save as it was. Without it a writer saved a file its own opener
/// then refused (a dedicated server, a host, a handover).
///
/// The decode half runs once per save, in the one writer that commits the bytes (the 2026-12 security
/// review): `save_transaction::write`, `save::write_first_save`, a fork's and a snapshot's own write. A
/// preflight on the game or tick thread ([`check_world_dat_len`]) checks the length only, so an autosave's
/// decode runs on its save thread.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn check_world_dat_size(encoded: &[u8]) -> Result<(), String> {
    check_world_dat_len(encoded)?;
    // The 2026-12 security review: the opener also bounds what a decode allocates, so the game never
    // writes a world it would then refuse to open. Only that refusal counts here (bytes that don't
    // decode at all are a writer's own test input, never a save).
    if crate::save::world_dat_too_big_to_open(encoded) {
        return Err(format!("{TOO_BIG_TO_SAVE}. It would need more memory to open than the game allows. Nothing was written"));
    }
    Ok(())
}

/// The save guard's length half: past [`world_dat_cap`] the save is refused. A preflight runs this before
/// it settles or stages anything; the writer it hands the bytes to runs the whole [`check_world_dat_size`]
/// before it commits them. A decode refusal found there leaves only a joiner stage for a `world.dat` that
/// never committed, which the next settle drops (`joiner_stage::settle`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn check_world_dat_len(encoded: &[u8]) -> Result<(), String> {
    let cap = world_dat_cap();
    if encoded.len() <= cap {
        return Ok(());
    }
    // A single byte over must never read as "64.0 MiB over 64.0 MiB".
    let over = encoded.len() - cap;
    let unit = if over == 1 { "byte" } else { "bytes" };
    Err(format!(
        "{TOO_BIG_TO_SAVE}. World data is {over} {unit} over the {} limit. Nothing was written",
        crate::save_headroom::amount(cap as u64)
    ))
}

/// Read the version from a footer-sized tail, or `None` if it is not a footer.
pub fn footer_version(tail: &[u8]) -> Option<u32> {
    if tail.len() != SAVE_FOOTER_LEN || tail[4..] != SAVE_FOOTER_MAGIC {
        return None;
    }
    Some(u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]))
}

/// Split a `world.dat` into its bincode payload and footer version. A stream
/// without the footer (every save written before it existed) comes back whole,
/// with `None`.
pub fn split_save_footer(data: &[u8]) -> (&[u8], Option<u32>) {
    if data.len() >= SAVE_FOOTER_LEN {
        let at = data.len() - SAVE_FOOTER_LEN;
        if let Some(v) = footer_version(&data[at..]) {
            return (&data[..at], Some(v));
        }
    }
    (data, None)
}

/// The refusal for a footer version, if this build must not open it.
pub fn check_version(found: Option<u32>) -> Result<(), WorldSaveError> {
    match found {
        Some(found) if found > SAVE_FORMAT_VERSION => Err(WorldSaveError::NewerVersion {
            found,
            supported: SAVE_FORMAT_VERSION,
        }),
        _ => Ok(()),
    }
}

/// The footer version of the `world.dat` at `path`, reading only its last
/// [`SAVE_FOOTER_LEN`] bytes. `Ok(None)` for a missing, short or footer-less file.
/// Any other I/O error is `Err`: an unreadable `world.dat` is not "a save without a
/// footer" — its version is unknown, so the caller refuses the world rather than
/// open it or write over it (Spec 02 §8.4).
#[cfg(not(target_arch = "wasm32"))]
pub fn file_footer_version(path: &std::path::Path) -> Result<Option<u32>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("open: {e}")),
    };
    let meta = f.metadata().map_err(|e| format!("stat: {e}"))?;
    if !meta.is_file() {
        return Err("not a file".to_string());
    }
    if meta.len() < SAVE_FOOTER_LEN as u64 {
        return Ok(None);
    }
    f.seek(SeekFrom::End(-(SAVE_FOOTER_LEN as i64)))
        .map_err(|e| format!("seek: {e}"))?;
    let mut tail = [0u8; SAVE_FOOTER_LEN];
    f.read_exact(&mut tail).map_err(|e| format!("read: {e}"))?;
    Ok(footer_version(&tail))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::minimal_world_save_for_tests;

    /// A save bump must touch the spec: Spec 02 states the format in force, and
    /// this fails the moment the constant and that sentence disagree.
    #[test]
    fn spec_02_states_the_current_save_format_version() {
        let spec = include_str!("../../../docs/spec/02-world-format.md");
        let sentence = format!("The current `SAVE_FORMAT_VERSION` is `{SAVE_FORMAT_VERSION}`");
        assert!(
            spec.contains(&sentence),
            "SAVE_FORMAT_VERSION is {SAVE_FORMAT_VERSION}: update the format-versioning \
             bullet in docs/spec/02-world-format.md to say \"{sentence}\" (and log the bump)"
        );
    }

    #[test]
    fn footer_round_trips() {
        let save = minimal_world_save_for_tests(7);
        let bytes = encode_world_save(&save).unwrap();
        let (payload, version) = split_save_footer(&bytes);
        assert_eq!(version, Some(SAVE_FORMAT_VERSION));
        assert_eq!(payload, bincode::serialize(&save).unwrap().as_slice());
        assert_eq!(&bytes[bytes.len() - 8..], b"AXSAVEv1");
        assert_eq!(
            bytes[bytes.len() - SAVE_FOOTER_LEN..bytes.len() - 8],
            SAVE_FORMAT_VERSION.to_le_bytes(),
            "version is a little-endian u32 just before the magic"
        );
    }

    #[test]
    fn footerless_bytes_come_back_whole() {
        let plain = bincode::serialize(&minimal_world_save_for_tests(7)).unwrap();
        assert_eq!(split_save_footer(&plain), (plain.as_slice(), None));
        assert_eq!(split_save_footer(b"short"), (&b"short"[..], None));
        assert_eq!(split_save_footer(&[]), (&[][..], None));
        // The magic alone, with no room for a version, is not a footer.
        assert_eq!(split_save_footer(b"AXSAVEv1").1, None);
    }

    #[test]
    fn only_a_newer_version_is_refused() {
        assert!(check_version(None).is_ok(), "footer-less = legacy, opened as before");
        assert!(check_version(Some(1)).is_ok());
        assert!(check_version(Some(SAVE_FORMAT_VERSION)).is_ok());
        assert_eq!(
            check_version(Some(SAVE_FORMAT_VERSION + 1)),
            Err(WorldSaveError::NewerVersion {
                found: SAVE_FORMAT_VERSION + 1,
                supported: SAVE_FORMAT_VERSION,
            })
        );
    }

    #[test]
    fn newer_version_error_reads_as_the_lobby_message() {
        let e = WorldSaveError::NewerVersion { found: 99, supported: 52 };
        assert!(e.is_newer_version());
        let s: String = e.into();
        assert_eq!(
            s,
            "This world was saved by a newer version of Axe'n'Stax. Update the game to open it."
        );
        assert!(is_newer_world_error(&format!("import failed: {s}")));
        assert!(!is_newer_world_error("deserialize (legacy fallback): io error"));
        assert!(!WorldSaveError::Undecodable("x".into()).is_newer_version());
        assert!(!WorldSaveError::Unreadable("x".into()).is_newer_version());
    }

    #[test]
    fn unopenable_message_names_the_cause_and_says_nothing_changed() {
        let m = unopenable_message("world.dat can't be read (Permission denied)");
        assert_eq!(
            m,
            "This world couldn't be opened: world.dat can't be read (Permission denied). \
             Nothing was changed."
        );
        assert_eq!(unopenable_message(&m), m, "idempotent");
        assert_eq!(unopenable_message("x."), unopenable_message("x"), "no double full stop");
        assert_eq!(
            unopenable_message(&format!("load: {NEWER_WORLD_MESSAGE}")),
            NEWER_WORLD_MESSAGE,
            "the newer-version refusal keeps its own wording"
        );
        assert_eq!(
            WorldSaveError::Unreadable("world.dat can't be read (x)".into()).to_string(),
            unopenable_message("world.dat can't be read (x)")
        );
    }

    /// TRIPWIRE: appending a `WorldSave` field without bumping
    /// `WORLD_SAVE_FIELD_COUNT` (and so `SAVE_FORMAT_VERSION`) fails here. serde's
    /// JSON object for `WorldSave` has one key per serialised field — the same
    /// fields, in the same order, that bincode writes positionally (the struct has
    /// no `skip`/`skip_serializing_if`, which would make the two differ).
    #[test]
    fn world_save_field_count_tripwire() {
        let v = serde_json::to_value(minimal_world_save_for_tests(1)).unwrap();
        let fields = v.as_object().expect("WorldSave serialises as a struct").len();
        assert_eq!(
            fields as u32, WORLD_SAVE_FIELD_COUNT,
            "WorldSave has {fields} fields but WORLD_SAVE_FIELD_COUNT is \
             {WORLD_SAVE_FIELD_COUNT}. You appended a field: bump WORLD_SAVE_FIELD_COUNT \
             (which bumps SAVE_FORMAT_VERSION) so older builds refuse the new saves \
             instead of truncating them, and add the field to the tolerant reader."
        );
        assert_eq!(SAVE_FORMAT_VERSION, WORLD_SAVE_FIELD_COUNT + SAVE_LAYOUT_REVISION);
    }

    /// Building variants (block ids 320..=372) moved the format version one step
    /// (to 58; terrain's field 55 made it 59, the authority clock's field 56 made
    /// it 60) so builds that don't know the ids refuse the world instead of
    /// loading them as AIR and saving the holes back.
    #[test]
    fn a_world_written_now_carries_the_building_variants_version() {
        // 92 for crop clocks and Scythe, over 91 as of the Libraries' shelves (field 71, the same unreleased revision 20), over
        // 90 as of the Aqueduct (layout revision 20, Great Work id 4, still 70 fields), over
        // 89 as of Plans carrying block state and Tier 3 books (field 70, `sign_writers`, and layout revision 19:
        // a version-3 Plan's state bytes, the Book item row and material 170; 88 was the block-state lane alone), over
        // 87 as of Tier 3 S8b P1 (layout revision 18: the blimp pet row and the Blimp Envelope, no field), over
        // 86 as of Tier 3 S9-2 (field 69, `works`, and layout revision 17: the Great Works blocks 389 to 392), over
        // 84 as of Tier 3 S8a (layout revision 16: the Gas Works, block 388, and device tag 18), over
        // 83 as of Tier 3 S12a (field 68, `gates`, and layout revision 15: the Gate Arch and the Signal Lamp,
        // blocks 386 and 387), over 81 as of Tier 3 S11 (fields 66 and 67, `plan_makers` and `plan_marks`, and layout revision 14: the mark key on a Plan and a plaque row), over 78 = main 0.2.42 merged into Tier 3 (layout revision 13: Cobbled Deepslate, block 385, beside Tier 3's blocks 381..=384), over 77 = Tier 3 S6a's `plan_keep` field (65), 76 = Tier 3 S5's Bloomery (block 384, layout revision 12), 75 = Tier 3 S3's Sawmill and Stone Mill (blocks 382 and 383, layout revision 11), 74 = Tier 3 S1's Hearth (block 381, layout revision 10), 73 = Tier 3 S1's `places` field (64) and main 0.2.42's Cobbled Deepslate (63 fields + layout revision 10), 72 = the hand lantern (block 380, layout revision 9), 71 = the off-hand slot's `player_offhands` field, 70 = the `/weather clear` hold's `weather_clear_until` field and 69 = living world Tier 2 S7's `site_boards` field and block 379; S6 took 378).
        assert_eq!(SAVE_FORMAT_VERSION, 92, "72 fields + layout revision 20");
        // The world holds no new block, and still carries the new version.
        let bytes = encode_world_save(&minimal_world_save_for_tests(5)).unwrap();
        assert_eq!(split_save_footer(&bytes).1, Some(92));
        assert!(check_version(split_save_footer(&bytes).1).is_ok(), "this build opens its own save");
        // A format-91 build refuses 92 by the same rule that refuses 93 here.
        assert_eq!(
            check_version(Some(93)),
            Err(WorldSaveError::NewerVersion { found: 93, supported: 92 }),
            "a footer one version past this build is refused"
        );
        let mut next = bincode::serialize(&minimal_world_save_for_tests(5)).unwrap();
        next.extend_from_slice(&footer_bytes(SAVE_FORMAT_VERSION + 1));
        let (_, v) = split_save_footer(&next);
        assert!(check_version(v).unwrap_err().is_newer_version());
    }

    /// TRIPWIRE: the newest table row is this build's own footer and field count.
    /// Appending a `WorldSave` field (or bumping the layout revision) moves
    /// `SAVE_FORMAT_VERSION`; this fails until `FOOTER_FIELD_COUNTS` gains a row
    /// for the new version, so saves of the previous version keep loading.
    #[test]
    fn footer_table_tripwire_newest_entry_is_this_build() {
        let (version, counts) = *FOOTER_FIELD_COUNTS.last().unwrap();
        assert_eq!(
            (version, counts),
            (SAVE_FORMAT_VERSION, &[WORLD_SAVE_FIELD_COUNT][..]),
            "SAVE_FORMAT_VERSION / WORLD_SAVE_FIELD_COUNT moved: add a row to \
             FOOTER_FIELD_COUNTS for the new version and keep the old rows"
        );
        assert!(
            FOOTER_FIELD_COUNTS.windows(2).all(|w| w[0].0 < w[1].0),
            "rows must be strictly ascending by footer version"
        );
        for (v, counts) in FOOTER_FIELD_COUNTS {
            assert!(*v >= 53, "footers below 53 are not strictly checked");
            assert!(!counts.is_empty());
            assert!(counts.iter().all(|c| *c <= WORLD_SAVE_FIELD_COUNT));
            assert!(counts.windows(2).all(|w| w[0] < w[1]));
        }
        assert_eq!(allowed_field_counts(SAVE_FORMAT_VERSION), &[WORLD_SAVE_FIELD_COUNT]);
        assert!(allowed_field_counts(56).is_empty(), "no commit on main ever wrote footer 56");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn file_footer_version_reads_only_the_tail() {
        let dir = std::env::temp_dir()
            .join(format!("axenstax-footer-{:?}", std::thread::current().id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("world.dat");
        std::fs::write(&p, encode_world_save(&minimal_world_save_for_tests(3)).unwrap()).unwrap();
        assert_eq!(file_footer_version(&p), Ok(Some(SAVE_FORMAT_VERSION)));
        std::fs::write(&p, bincode::serialize(&minimal_world_save_for_tests(3)).unwrap()).unwrap();
        assert_eq!(file_footer_version(&p), Ok(None), "footer-less legacy file");
        std::fs::write(&p, b"tiny").unwrap();
        assert_eq!(file_footer_version(&p), Ok(None));
        assert_eq!(file_footer_version(&dir.join("missing.dat")), Ok(None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An unreadable `world.dat` is an error, not "no footer": its version is
    /// unknown, so the world must be refused rather than opened or written.
    /// (A directory in its place fails the read without needing permissions, so
    /// the test also holds as root.)
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn file_footer_version_reports_an_unreadable_file() {
        let dir = std::env::temp_dir()
            .join(format!("axenstax-footer-io-{:?}", std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("world.dat")).unwrap();
        assert!(file_footer_version(&dir.join("world.dat")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
