//! Tier 3 S12c (spec B §5.3, "A host leaving their own world") — the way home, kept on disk.
//!
//! A crossing's [`crate::gate_travel::Transit`] lives in memory; if the app closes while the rider is in the
//! far world, the way home would be lost. So when a ride out's saving leave lands, the rider's machine also
//! writes one row, `{ far host persona hex -> home world folder + that world's identity }`, into
//! `home_lines.json` in the folder of the persona that crossed (`persona_store::Stores::home_lines`, chosen
//! from the crossing, never from whoever is signed in later): a home line belongs to the persona that made it,
//! and another persona (or nobody) never reads it. When a `Far` trigger finds no Transit in memory (after a
//! restart), the row for the host the client is joined to is the way home; it is removed once the home world
//! has opened, when the Travelling screen is closed, and when a newer crossing to the same host replaces it,
//! and only when the row is still the one that crossing wrote ([`Kept::spend`]).
//!
//! Fix round 1: a row names a folder only as the game itself names one ([`plain_folder`]), the folder must be
//! a real folder directly under the worlds folder ([`under_worlds_root`]), and the world there must still be
//! the one that was left (its `created_at` and seed) and be recorded as the crossing persona's own
//! ([`check_home`]). Every read is of a plain file that cannot hold the frame up, and every change takes the
//! file's lock without waiting (another holder: the change is given up and logged).
//!
//! The sign-in generation a Transit also checks is not kept: it is a count within one run of the app, so it
//! means nothing after a restart. The file names nobody but hosts this persona already has as contacts, holds
//! no position, and never leaves this machine. A file that is missing, past its bound or unreadable holds no
//! lines (the world stays in the world list). Native only.
#![cfg(not(target_arch = "wasm32"))]

use crate::gates::Persona;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The file, in the persona's folder.
pub const FILE_NAME: &str = "home_lines.json";
/// The most bytes read.
pub const MAX_BYTES: u64 = 16 * 1024;
/// S12e — how long a row whose crossing has not landed is kept before the next change of the file cleans it
/// away (it is no way home meanwhile). A crossing lands or fails within a few minutes; an hour is ample.
pub const UNLANDED_SECS: u64 = 60 * 60;
/// The most rows kept (one a far host).
pub const MAX_LINES: usize = 32;
/// The longest home world folder name kept.
const MAX_FOLDER_CHARS: usize = 128;
/// The most bytes of a world's `world_meta.json` the identity check reads.
const MAX_META_BYTES: u64 = 256 * 1024;
/// The longest `created_at` a row carries (the game writes an RFC 3339 time of about 25 bytes). A longer one
/// is a hand-made world's, and would make the file too large to read back (the 2026-12 security review, B10).
const MAX_CREATED_AT_BYTES: usize = 64;

/// One way home: the world folder and the identity of the world that was in it when the rider left (the
/// `created_at` and seed in its `world_meta.json`, which no save changes), so a world made later under the
/// same folder name is not taken for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeLine {
    pub world: String,
    pub created_at: String,
    pub seed: u32,
}

/// One row of the file: the way home, and (S12e) whether its crossing has landed yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    #[serde(flatten)]
    pub line: HomeLine,
    /// S12e — the time (Unix seconds) the row was written at the ride out, while its crossing has not yet
    /// landed in the far world; `None` once it has. A row with a time is no way home ([`HomeLines::home_for`])
    /// and is cleaned away once older than [`UNLANDED_SECS`] ([`HomeLines::expire`]). An S12c row has no
    /// field and reads as landed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlanded_since: Option<u64>,
}

/// The file's contents.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeLines {
    pub version: u32,
    /// Far host persona (64 lower-case hex) -> the way home.
    #[serde(default)]
    pub lines: BTreeMap<String, Row>,
}

/// Now, in Unix seconds (0 if the clock reads before 1970).
fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A world folder name a row may carry: one name as the game itself makes them (`save::sanitize_folder_name`:
/// lower-case letters, digits, `_` and `-`), and not a reserved one (`save::is_reserved_folder`: Windows
/// device names, the Trial arenas, the Workshop, the joined world). So never a separator, a dot, a drive
/// prefix (`C:other`) or anything else a path join could read as more than one plain part.
pub fn plain_folder(name: &str) -> bool {
    if name.is_empty() || name.chars().count() > MAX_FOLDER_CHARS || crate::save::is_reserved_folder(name) {
        return false;
    }
    // Old profile imports used the display suffix in the actual folder. Accept only
    // those exact suffixes after a slug, preserving the full name for identity checks.
    let base = if let Some((base, tail)) = name.split_once(" (") {
        let Some(suffix) = tail.strip_suffix(')') else { return false };
        let (kind, number) = suffix.split_once(' ').map_or((suffix, None), |(k, n)| (k, Some(n)));
        if !matches!(kind, "web" | "imported")
            || number.is_some_and(|n| !n.parse::<u32>().is_ok_and(|i| i >= 2 && i.to_string() == n))
        {
            return false;
        }
        base
    } else {
        name
    };
    !base.is_empty() && base.chars().all(|c| (c.is_alphanumeric() && !c.is_uppercase()) || c == '_' || c == '-')
}

/// Whether `folder` is a real folder directly under the worlds folder, with both resolved (so a link, there
/// or above, cannot lead out of it), and its `world.dat` (and `world_meta.json`, when there) are plain files.
pub fn under_worlds_root(folder: &str) -> bool {
    if !plain_folder(folder) {
        return false;
    }
    let root = crate::save::worlds_root();
    let dir = root.join(folder);
    let (Ok(root_resolved), Ok(dir_meta)) = (root.canonicalize(), std::fs::symlink_metadata(&dir)) else {
        return false;
    };
    if !dir_meta.is_dir() || dir.canonicalize().ok().as_deref().and_then(Path::parent) != Some(root_resolved.as_path()) {
        return false;
    }
    let plain = |name: &str| std::fs::symlink_metadata(dir.join(name)).map(|m| m.is_file());
    plain("world.dat").unwrap_or(false) && plain("world_meta.json").unwrap_or(true)
}

/// The line for the world in `folder` now, and the owner its info records. `Err` says why there is none.
fn line_now(folder: &str) -> Result<(HomeLine, Option<String>), &'static str> {
    if !plain_folder(folder) {
        return Err("not a world folder");
    }
    if !under_worlds_root(folder) {
        return Err("not a world under the worlds folder");
    }
    let path = crate::save::world_dir(folder).join("world_meta.json");
    let bytes = crate::bounded::read_regular_file(&path, MAX_META_BYTES)
        .ok()
        .flatten()
        .ok_or("the world's info cannot be read")?;
    let meta: crate::save::WorldMeta = serde_json::from_slice(&bytes).map_err(|_| "the world's info cannot be read")?;
    if meta.created_at.len() > MAX_CREATED_AT_BYTES {
        return Err("the world's info is not one the game wrote");
    }
    Ok((HomeLine { world: folder.to_string(), created_at: meta.created_at, seed: meta.seed }, meta.owner_pubkey))
}

/// At departure: the line to keep for `folder`, only for a world recorded as `persona`'s own (a save made
/// while signed in claims an unowned world for its persona, so the saving leave of a ride out records it).
pub fn departing_line(folder: &str, persona: &Persona) -> Result<HomeLine, &'static str> {
    let (line, owner) = line_now(folder)?;
    if owner.as_deref() != Some(hex::encode(persona).as_str()) {
        return Err("the world is not recorded as this persona's");
    }
    Ok(line)
}

/// On the way home: whether the world `line` names is still the world that was left, and still recorded as
/// `persona`'s. `Err` says why not; nothing is opened.
pub fn check_home(line: &HomeLine, persona: &Persona) -> Result<(), &'static str> {
    let (now, owner) = line_now(&line.world)?;
    if now != *line {
        return Err("another world is in that folder now");
    }
    if owner.as_deref() != Some(hex::encode(persona).as_str()) {
        return Err("the world is not recorded as this persona's");
    }
    Ok(())
}

impl HomeLines {
    /// The way home through `far`'s arch, if a row names one whose crossing landed (S12e: a crossing that
    /// never reached the far world leaves no way home on disk).
    pub fn home_for(&self, far: &Persona) -> Option<&HomeLine> {
        self.lines
            .get(&hex::encode(far))
            .filter(|r| r.unlanded_since.is_none())
            .map(|r| &r.line)
            .filter(|h| plain_folder(&h.world))
    }

    /// Keep (or replace) the row for `far`, not landed yet (written now). A full table drops its first row to
    /// make room.
    pub fn keep(&mut self, far: &Persona, home: HomeLine) -> Result<(), &'static str> {
        self.keep_at_time(far, home, now_secs())
    }

    /// [`Self::keep`], written at `now`.
    pub fn keep_at_time(&mut self, far: &Persona, home: HomeLine, now: u64) -> Result<(), &'static str> {
        if !plain_folder(&home.world) {
            return Err("not a world folder");
        }
        let key = hex::encode(far);
        if !self.lines.contains_key(&key) {
            while self.lines.len() >= MAX_LINES {
                let Some(first) = self.lines.keys().next().cloned() else { break };
                self.lines.remove(&first);
            }
        }
        self.lines.insert(key, Row { line: home, unlanded_since: Some(now) });
        Ok(())
    }

    /// S12e — the crossing that wrote `line` for `far` landed: the row is a way home from now on. Only that
    /// row (a newer crossing's stays as it is); whether it changed.
    pub fn land(&mut self, far: &Persona, line: &HomeLine) -> bool {
        match self.lines.get_mut(&hex::encode(far)) {
            Some(row) if row.line == *line && row.unlanded_since.is_some() => {
                row.unlanded_since = None;
                true
            }
            _ => false,
        }
    }

    /// S12e — drop every row whose crossing never landed and that was written more than [`UNLANDED_SECS`]
    /// before `now` (or claims a time well after it: the clock was set back). A landed row is never dropped
    /// here, and neither is a crossing's row still in flight. Whether anything went.
    pub fn expire(&mut self, now: u64) -> bool {
        let before = self.lines.len();
        self.lines.retain(|_, r| match r.unlanded_since {
            None => true,
            Some(t) => now.saturating_sub(t) <= UNLANDED_SECS && t <= now.saturating_add(UNLANDED_SECS),
        });
        self.lines.len() != before
    }

    /// Remove the row for `far` only when it is `line` (a newer crossing's row stays); whether it was.
    pub fn forget(&mut self, far: &Persona, line: &HomeLine) -> bool {
        let key = hex::encode(far);
        if self.lines.get(&key).map(|r| &r.line) != Some(line) {
            return false;
        }
        self.lines.remove(&key).is_some()
    }
}

/// The rows at `path`. A missing file is none; past its bound, not a plain file, unreadable or not this file
/// is `Err`. Never waits (`bounded::read_regular_file`).
pub fn read(path: &Path) -> Result<HomeLines, String> {
    let bytes = match crate::bounded::read_regular_file(path, MAX_BYTES) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Ok(HomeLines::default()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let lines: HomeLines = serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    if lines.version != 1 || lines.lines.len() > MAX_LINES {
        return Err(format!("{}: not a home lines file", path.display()));
    }
    Ok(lines)
}

/// The way home `path` keeps for `far`; `None` when there is none or the file cannot be read.
pub fn home_at(path: &Path, far: &Persona) -> Option<HomeLine> {
    match read(path) {
        Ok(lines) => lines.home_for(far).cloned(),
        Err(why) => {
            log::warn!("home lines: {why}; no way home is read from it");
            None
        }
    }
}

/// Change the rows at `path` under the folder's lock, taken without waiting (read, `change`, write; private to
/// this user). Another holder of the lock: nothing is changed and `Err` says so. A file that cannot be read
/// is replaced only by a keep (it held no usable way home).
pub fn change(path: &Path, change: impl FnOnce(&mut HomeLines) -> Result<bool, &'static str>) -> Result<(), String> {
    let held = crate::save::try_lock_beside(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let Some(_held) = held else {
        return Err(format!("{}: in use by another process; not changed", path.display()));
    };
    let mut lines = read(path).unwrap_or_default();
    lines.version = 1;
    // S12e — every change also cleans away the rows of crossings that never landed and are past their time.
    let expired = lines.expire(now_secs());
    if !change(&mut lines).map_err(str::to_string)? && !expired {
        return Ok(());
    }
    let bytes = serde_json::to_vec_pretty(&lines).map_err(|e| e.to_string())?;
    // Never write a file `read` would refuse: that would lose every other way home at the next change
    // (the 2026-12 security review, B10). The old file stays.
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("{}: the ways home would not fit the file; not changed", path.display()));
    }
    crate::letters::write_file(path, &bytes)
}

/// Keep the way home `home` for a crossing to `far`, in `path`.
pub fn keep_at(path: &Path, far: &Persona, home: &HomeLine) -> Result<(), String> {
    change(path, |l| l.keep(far, home.clone()).map(|()| true))
}

/// Forget the way home for `far` in `path` when it is still `line`, landed or not (nothing written otherwise).
pub fn forget_at(path: &Path, far: &Persona, line: &HomeLine) -> Result<(), String> {
    if !read(path).is_ok_and(|l| l.lines.get(&hex::encode(far)).map(|r| &r.line) == Some(line)) {
        return Ok(());
    }
    change(path, |l| Ok(l.forget(far, line)))
}

/// S12e — mark the row for `far` in `path` landed when it is still `line` (nothing written otherwise).
pub fn land_at(path: &Path, far: &Persona, line: &HomeLine) -> Result<(), String> {
    if !read(path).is_ok_and(|l| l.lines.get(&hex::encode(far)).is_some_and(|r| r.line == *line && r.unlanded_since.is_some())) {
        return Ok(());
    }
    change(path, |l| Ok(l.land(far, line)))
}

/// The file of `persona` (never "whoever is signed in now": the persona that crossed).
pub fn path_for(persona: &Persona) -> Option<PathBuf> {
    crate::persona_store::Stores::persona_at(crate::data_dir::data_root(), *persona).home_lines()
}

/// The signed-in persona's file, if anyone is signed in.
#[cfg(test)]
pub fn current_path() -> Option<PathBuf> {
    crate::persona_store::Stores::current().home_lines()
}

/// The row a crossing wrote (or would have, when the write failed): its file, the far host and the line.
/// The way home spends exactly this row, and only once the home world has opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub path: PathBuf,
    pub far: Persona,
    pub line: HomeLine,
}

impl Kept {
    /// Remove this row if it is still there and still this one (a failure is only logged: a row left behind
    /// is a way home the player still has).
    pub fn spend(&self) {
        if let Err(why) = forget_at(&self.path, &self.far, &self.line) {
            log::warn!("gate: the used way home was not removed from disk ({why})");
        }
    }

    /// S12e — this row's crossing landed in the far world: from now on it is a way home that survives a
    /// restart (a failure is only logged: this run's way home is in memory).
    pub fn land(&self) {
        if let Err(why) = land_at(&self.path, &self.far, &self.line) {
            log::warn!("gate: the way home was not marked as landed on disk ({why})");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAR: Persona = [7u8; 32];
    const OTHER: Persona = [8u8; 32];

    fn hl(world: &str) -> HomeLine {
        HomeLine { world: world.to_string(), created_at: "2026-12-10T00:00:00Z".to_string(), seed: 7 }
    }

    fn world(line: Option<HomeLine>) -> Option<String> {
        line.map(|l| l.world)
    }

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("axenstax-home-lines-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn home_line_round_trips_and_is_forgotten() {
        let d = dir("round");
        let path = d.join(FILE_NAME);
        assert_eq!(home_at(&path, &FAR), None, "no file, no way home");
        keep_at(&path, &FAR, &hl("my_world")).unwrap();
        keep_at(&path, &OTHER, &hl("other_world")).unwrap();
        land_at(&path, &FAR, &hl("my_world")).unwrap();
        land_at(&path, &OTHER, &hl("other_world")).unwrap();
        assert_eq!(world(home_at(&path, &FAR)).as_deref(), Some("my_world"));
        keep_at(&path, &FAR, &hl("newer")).unwrap();
        land_at(&path, &FAR, &hl("newer")).unwrap();
        assert_eq!(world(home_at(&path, &FAR)).as_deref(), Some("newer"), "a newer crossing replaces the row");
        forget_at(&path, &FAR, &hl("my_world")).unwrap();
        assert!(home_at(&path, &FAR).is_some(), "a newer row is not spent by the older crossing");
        forget_at(&path, &FAR, &hl("newer")).unwrap();
        assert_eq!(home_at(&path, &FAR), None, "used: gone");
        assert_eq!(world(home_at(&path, &OTHER)).as_deref(), Some("other_world"), "the other row stays");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn home_line_file_is_private() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = dir("private");
        let path = d.join(FILE_NAME);
        keep_at(&path, &FAR, &hl("w")).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn home_line_bad_file_or_folder_holds_no_way_home() {
        let d = dir("bad");
        let path = d.join(FILE_NAME);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&path, b"not json").unwrap();
        assert_eq!(home_at(&path, &FAR), None, "unreadable: none");
        std::fs::write(&path, vec![b' '; (MAX_BYTES + 1) as usize]).unwrap();
        assert_eq!(home_at(&path, &FAR), None, "past its bound: none");
        let mut lines = HomeLines { version: 1, ..Default::default() };
        assert!(lines.keep(&FAR, hl("../escape")).is_err());
        assert!(lines.keep(&FAR, hl("a/b")).is_err());
        assert!(lines.keep(&FAR, hl("")).is_err());
        lines.lines.insert(hex::encode(FAR), Row { line: hl("../escape"), unlanded_since: None });
        assert_eq!(lines.home_for(&FAR), None, "a hand-edited path part is not a way home");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Fix round 1 (blocker) — only a folder name the game itself makes: one plain part of letters, digits,
    /// `_` and `-`; never a Windows drive-relative name, a reserved device name, a dot or a separator.
    #[test]
    fn home_line_folder_is_one_name_the_game_makes() {
        let mut lines = HomeLines { version: 1, ..Default::default() };
        for bad in ["C:other", "c:", "con", "NUL", "com1", "lpt9.txt", "a.b", ".hidden", "exp-arena", "remote_game", "a b", "\\?\\x"] {
            assert!(lines.keep(&FAR, hl(bad)).is_err(), "{bad:?} is not a world folder the game makes");
        }
        lines.keep(&FAR, hl("my_world-2")).expect("a game-made name");
        for old in ["valley (web)", "valley (web 2)", "valley (imported 12)"] {
            lines.keep(&FAR, hl(old)).expect("old import");
        }
        for bad in [" (web)", "a/b (web)", "a (web 01)", "a (web 1)", "a (web 2)/b", "a (web) (web)", "a (other)"] {
            assert!(!plain_folder(bad), "{bad}");
        }
    }

    /// Fix round 1 (frame stall) — a home lines path that is a FIFO is never opened (it would block until a
    /// writer came): no way home is read from it, at once.
    #[cfg(unix)]
    #[test]
    fn home_line_fifo_is_not_waited_on() {
        let d = dir("fifo");
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join(FILE_NAME);
        let c = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0, "made a fifo");
        let (tx, rx) = std::sync::mpsc::channel();
        let p = path.clone();
        std::thread::spawn(move || {
            let _ = tx.send(home_at(&p, &FAR));
        });
        let read = rx.recv_timeout(std::time::Duration::from_secs(3));
        // Unblock a reader that did open it, so the thread ends.
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            let _ = std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(&path);
        }
        assert_eq!(read, Ok(None), "the fifo is refused at once, with no way home");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Fix round 1 (frame stall) — another process holding the file's lock does not hold up a change: it
    /// gives up at once and says so.
    #[test]
    fn home_line_change_does_not_wait_for_a_held_lock() {
        let d = dir("lock");
        let path = d.join(FILE_NAME);
        let _held = crate::save::lock_beside(&path).expect("held elsewhere");
        let (tx, rx) = std::sync::mpsc::channel();
        let p = path.clone();
        std::thread::spawn(move || {
            let _ = tx.send(keep_at(&p, &FAR, &hl("w")).is_err());
        });
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(3)), Ok(true), "refused at once, not waited");
        drop(_held);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A world folder `name` under the test's worlds root, made at `created_at` with `seed`, owned by `owner`.
    fn make_world(name: &str, created_at: &str, seed: u32, owner: Option<&Persona>) {
        let dir = crate::save::world_dir(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("world.dat"), b"x").unwrap();
        let mut meta = crate::save::WorldMeta::new(name);
        meta.created_at = created_at.to_string();
        meta.seed = seed;
        meta.owner_pubkey = owner.map(hex::encode);
        std::fs::write(dir.join("world_meta.json"), serde_json::to_vec(&meta).unwrap()).unwrap();
    }

    /// Fix round 1 (blocker) — a folder that leads out of the worlds folder through a link (the folder
    /// itself, or its world.dat) is not a way home.
    #[cfg(unix)]
    #[test]
    fn home_line_never_leads_out_of_the_worlds_folder() {
        let _g = crate::save::WorldsRootGuard::new("home-lines-escape");
        const ME: Persona = [3u8; 32];
        make_world("home", "t1", 5, Some(&ME));
        assert!(under_worlds_root("home"), "control: a real world folder");
        let outside = dir("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("world.dat"), b"x").unwrap();
        std::os::unix::fs::symlink(&outside, crate::save::world_dir("linked")).unwrap();
        assert!(!under_worlds_root("linked"), "a linked folder leads out");
        assert!(departing_line("linked", &ME).is_err());
        let dat = crate::save::world_dir("home").join("world.dat");
        std::fs::remove_file(&dat).unwrap();
        std::os::unix::fs::symlink(outside.join("world.dat"), &dat).unwrap();
        assert!(!under_worlds_root("home"), "a linked world.dat leads out");
        let _ = std::fs::remove_dir_all(&outside);
    }

    /// Fix round 1 (major) — the way home opens only the world that was left, recorded as the crossing
    /// persona's: a world made later under the same folder, or another persona's world, is refused.
    #[test]
    fn home_line_names_that_world_and_its_owner() {
        let _g = crate::save::WorldsRootGuard::new("home-lines-identity");
        const ME: Persona = [3u8; 32];
        const THEM: Persona = [4u8; 32];
        make_world("home", "2026-12-10T10:00:00Z", 5, Some(&ME));
        let line = departing_line("home", &ME).expect("my world");
        assert_eq!(check_home(&line, &ME), Ok(()), "control: the same world, mine");
        assert!(departing_line("home", &THEM).is_err(), "not their world");
        assert!(check_home(&line, &THEM).is_err(), "another persona's way home does not open it");
        std::fs::remove_dir_all(crate::save::world_dir("home")).unwrap();
        make_world("home", "2026-12-10T11:00:00Z", 9, Some(&ME));
        assert!(check_home(&line, &ME).is_err(), "a world made later in that folder is not the one left");
        make_world("theirs", "t", 1, Some(&THEM));
        let crafted = HomeLine { world: "theirs".into(), created_at: "t".into(), seed: 1 };
        assert!(check_home(&crafted, &ME).is_err(), "a crafted row cannot open another persona's world");
        make_world("unowned", "t", 1, None);
        assert!(departing_line("unowned", &ME).is_err(), "an unowned world is not recorded as mine");
    }

    /// The 2026-12 security review, B10: a hand-made world's long `created_at` is no way home, and a change
    /// that would write a file too large to read back keeps the old file.
    #[test]
    fn a_long_created_at_is_refused_and_keeps_the_file() {
        let _g = crate::save::WorldsRootGuard::new("home-lines-long-created");
        const ME: Persona = [3u8; 32];
        make_world("big", &"x".repeat(20_000), 1, Some(&ME));
        assert!(departing_line("big", &ME).is_err(), "a 20 KB created_at is not a line");
        let d = dir("long-created");
        let path = d.join(FILE_NAME);
        keep_at(&path, &FAR, &hl("w")).expect("an ordinary row");
        land_at(&path, &FAR, &hl("w")).expect("landed");
        let long = HomeLine { world: "big".into(), created_at: "x".repeat(20_000), seed: 1 };
        assert!(keep_at(&path, &[9u8; 32], &long).is_err(), "a row past the file's bound is not written");
        assert_eq!(home_at(&path, &FAR), Some(hl("w")), "the existing row is still read back");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn home_line_table_is_bounded() {
        let mut lines = HomeLines { version: 1, ..Default::default() };
        for n in 0..(MAX_LINES as u8 + 5) {
            lines.keep(&[n; 32], hl("w")).unwrap();
        }
        assert_eq!(lines.lines.len(), MAX_LINES);
        assert!(lines.lines.contains_key(&hex::encode([MAX_LINES as u8 + 4; 32])), "the newest is kept");
    }

    #[test]
    fn home_line_belongs_to_its_persona() {
        let root = dir("persona");
        let mine = crate::persona_store::Stores::persona_at(root.clone(), [1u8; 32]).home_lines().unwrap();
        let theirs = crate::persona_store::Stores::persona_at(root.clone(), [2u8; 32]).home_lines().unwrap();
        assert_ne!(mine, theirs);
        keep_at(&mine, &FAR, &hl("w")).unwrap();
        assert_eq!(home_at(&theirs, &FAR), None, "another persona reads none of it");
        assert_eq!(crate::persona_store::Stores::signed_out_at(root.clone()).home_lines(), None, "signed out: no file");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// S12e — a row is a way home from the disk only once its crossing has landed in the far world: a row whose
    /// crossing never landed (the app closed on the Travelling screen, a join let go) is no way home, and the
    /// landing marks it. Spending works on a landed row as on any.
    #[test]
    fn a_row_whose_crossing_never_landed_is_no_way_home() {
        let d = dir("landed");
        let path = d.join(FILE_NAME);
        keep_at(&path, &FAR, &hl("home")).unwrap();
        assert_eq!(home_at(&path, &FAR), None, "written at the ride out, not landed: no way home");
        land_at(&path, &FAR, &hl("other")).unwrap();
        assert_eq!(home_at(&path, &FAR), None, "another crossing's landing marks nothing");
        land_at(&path, &FAR, &hl("home")).unwrap();
        assert_eq!(world(home_at(&path, &FAR)).as_deref(), Some("home"), "landed: the way home");
        forget_at(&path, &FAR, &hl("home")).unwrap();
        assert_eq!(read(&path).unwrap().lines.len(), 0, "spent");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// S12e — a row whose crossing never landed is cleaned from the file at the next change once it is older
    /// than [`UNLANDED_SECS`]; a landed row of any age stays, and so does a newer crossing's unlanded row.
    #[test]
    fn an_unlanded_row_is_cleaned_after_its_time() {
        let mut lines = HomeLines { version: 1, ..Default::default() };
        let now = 10_000_000;
        lines.keep_at_time(&FAR, hl("stale"), now - UNLANDED_SECS - 1).unwrap();
        lines.keep_at_time(&OTHER, hl("landed"), now - 10 * UNLANDED_SECS).unwrap();
        assert!(lines.land(&OTHER, &hl("landed")));
        lines.keep_at_time(&[9; 32], hl("in_flight"), now - 5).unwrap();
        assert!(lines.expire(now), "something was cleaned");
        assert!(!lines.lines.contains_key(&hex::encode(FAR)), "the stale unlanded row is gone");
        assert!(lines.home_for(&OTHER).is_some(), "a landed row stays, however old");
        assert!(lines.lines.contains_key(&hex::encode([9u8; 32])), "a crossing in flight keeps its row");
        assert!(!lines.expire(now), "nothing more to clean");

        let d = dir("expire");
        let path = d.join(FILE_NAME);
        std::fs::create_dir_all(&d).unwrap();
        let mut on_disk = HomeLines { version: 1, ..Default::default() };
        on_disk.keep_at_time(&FAR, hl("stale"), 1).unwrap();
        std::fs::write(&path, serde_json::to_vec(&on_disk).unwrap()).unwrap();
        keep_at(&path, &OTHER, &hl("w")).unwrap();
        assert!(!read(&path).unwrap().lines.contains_key(&hex::encode(FAR)), "cleaned at the next change");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// S12e — a row in the S12c shape (no landing mark) reads as landed: that build wrote rows only for its
    /// own crossings, and a crossing that never landed was its stated limit.
    #[test]
    fn an_s12c_row_reads_as_landed() {
        let d = dir("s12c");
        let path = d.join(FILE_NAME);
        std::fs::create_dir_all(&d).unwrap();
        let old = format!(
            r#"{{"version":1,"lines":{{"{}":{{"world":"home","created_at":"2026-12-10T00:00:00Z","seed":7}}}}}}"#,
            hex::encode(FAR)
        );
        std::fs::write(&path, old).unwrap();
        assert_eq!(world(home_at(&path, &FAR)).as_deref(), Some("home"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// S12e — a legacy world (a `world.dat` and no `world_meta.json`) left by a ride out gets its row: the ride
    /// out's saving leave writes the world's info (its `created_at` from the old file, its seed, and the persona
    /// signed in as owner), so the line is read from that, and the way home opens it.
    #[test]
    fn a_legacy_world_left_by_a_ride_out_gets_a_row() {
        let _g = crate::save::WorldsRootGuard::new("home-lines-legacy");
        const ME: Persona = [3u8; 32];
        let name = "legacy_home";
        let world = crate::world::World::new();
        let player = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 90.0, 0.0), 1.0);
        crate::save::with_signed_in_persona(None, || {
            crate::save::save_world(name, &world, std::slice::from_ref(&player), 42, &[], &[], None, None)
        })
        .expect("a world saved");
        std::fs::remove_file(crate::save::world_dir(name).join("world_meta.json")).unwrap();
        assert!(departing_line(name, &ME).is_err(), "control: no info on disk, no row");
        // The ride out's saving leave, signed in as ME.
        crate::save::with_signed_in_persona(Some(&hex::encode(ME)), || {
            crate::save::save_world(name, &world, std::slice::from_ref(&player), 42, &[], &[], None, None)
        })
        .expect("the saving leave");
        let line = departing_line(name, &ME).expect("a legacy world left by a ride out gets its row");
        assert_eq!(check_home(&line, &ME), Ok(()), "and the way home opens it");
    }
}
