//! Tier 3 S12c (spec B §5.3, "A host leaving their own world") — the way home, kept on disk.
//!
//! A crossing's [`crate::gate_travel::Transit`] lives in memory; if the app closes while the rider is in the
//! far world, the way home would be lost. So when a ride out's saving leave lands, the rider's machine also
//! writes one row, `{ far host persona hex -> home world folder }`, into `home_lines.json` in the signed-in
//! persona's own folder (`persona_store::Stores::home_lines`): a home line belongs to the persona that made it,
//! and another persona (or nobody) never reads it. When a `Far` trigger finds no Transit in memory (after a
//! restart), the row for the host the client is joined to is the way home; it is removed when used, when the
//! Travelling screen is closed, and when a newer crossing to the same host replaces it.
//!
//! The sign-in generation a Transit also checks is not kept: it is a count within one run of the app, so it
//! means nothing after a restart. The file names nobody but hosts this persona already has as contacts, holds
//! no position, and never leaves this machine. A file that is missing, past its bound or unreadable holds no
//! lines (the world stays in the world list). Native only.
#![cfg(not(target_arch = "wasm32"))]

use crate::gates::Persona;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The file, in the persona's folder.
pub const FILE_NAME: &str = "home_lines.json";
/// The most bytes read.
pub const MAX_BYTES: u64 = 16 * 1024;
/// The most rows kept (one a far host).
pub const MAX_LINES: usize = 32;
/// The longest home world folder name kept.
const MAX_FOLDER_CHARS: usize = 128;

/// The file's contents.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeLines {
    pub version: u32,
    /// Far host persona (64 lower-case hex) -> home world folder.
    #[serde(default)]
    pub lines: BTreeMap<String, String>,
}

/// A world folder name a row may carry: one plain path part.
fn plain_folder(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_FOLDER_CHARS
        && name != "."
        && name != ".."
        && !name.chars().any(|c| c == '/' || c == '\\' || c.is_control())
}

impl HomeLines {
    /// The home world a ride through `far`'s arch goes back to, if a row names it.
    pub fn home_for(&self, far: &Persona) -> Option<&str> {
        self.lines.get(&hex::encode(far)).map(String::as_str).filter(|h| plain_folder(h))
    }

    /// Keep (or replace) the row for `far`. A full table drops its first row to make room.
    pub fn keep(&mut self, far: &Persona, home: &str) -> Result<(), &'static str> {
        if !plain_folder(home) {
            return Err("not a world folder");
        }
        let key = hex::encode(far);
        if !self.lines.contains_key(&key) {
            while self.lines.len() >= MAX_LINES {
                let Some(first) = self.lines.keys().next().cloned() else { break };
                self.lines.remove(&first);
            }
        }
        self.lines.insert(key, home.to_string());
        Ok(())
    }

    /// Remove the row for `far`; whether there was one.
    pub fn forget(&mut self, far: &Persona) -> bool {
        self.lines.remove(&hex::encode(far)).is_some()
    }
}

/// The rows at `path`. A missing file is none; past its bound, unreadable or not this file is `Err`.
pub fn read(path: &Path) -> Result<HomeLines, String> {
    let bytes = match crate::bounded::read_file(path, MAX_BYTES) {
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

/// The home world `path` keeps for `far`; `None` when there is none or the file cannot be read.
pub fn home_at(path: &Path, far: &Persona) -> Option<String> {
    match read(path) {
        Ok(lines) => lines.home_for(far).map(str::to_string),
        Err(why) => {
            log::warn!("home lines: {why}; no way home is read from it");
            None
        }
    }
}

/// Change the rows at `path` under the folder's lock (read, `change`, write; private to this user). A file
/// that cannot be read is replaced only by a keep (it held no usable way home).
pub fn change(path: &Path, change: impl FnOnce(&mut HomeLines) -> Result<(), &'static str>) -> Result<(), String> {
    let _held = crate::save::lock_beside(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut lines = read(path).unwrap_or_default();
    lines.version = 1;
    change(&mut lines).map_err(str::to_string)?;
    let bytes = serde_json::to_vec_pretty(&lines).map_err(|e| e.to_string())?;
    crate::letters::write_file(path, &bytes)
}

/// Keep the way home to `home` for a crossing to `far`, in `path`.
pub fn keep_at(path: &Path, far: &Persona, home: &str) -> Result<(), String> {
    change(path, |l| l.keep(far, home))
}

/// Forget the way home for `far` in `path` (nothing written when there is none).
pub fn forget_at(path: &Path, far: &Persona) -> Result<(), String> {
    if !read(path).is_ok_and(|l| l.home_for(far).is_some()) {
        return Ok(());
    }
    change(path, |l| {
        l.forget(far);
        Ok(())
    })
}

/// The signed-in persona's file, if anyone is signed in.
pub fn current_path() -> Option<std::path::PathBuf> {
    crate::persona_store::Stores::current().home_lines()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAR: Persona = [7u8; 32];
    const OTHER: Persona = [8u8; 32];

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
        keep_at(&path, &FAR, "my_world").unwrap();
        keep_at(&path, &OTHER, "other_world").unwrap();
        assert_eq!(home_at(&path, &FAR).as_deref(), Some("my_world"));
        keep_at(&path, &FAR, "newer").unwrap();
        assert_eq!(home_at(&path, &FAR).as_deref(), Some("newer"), "a newer crossing replaces the row");
        forget_at(&path, &FAR).unwrap();
        assert_eq!(home_at(&path, &FAR), None, "used: gone");
        assert_eq!(home_at(&path, &OTHER).as_deref(), Some("other_world"), "the other row stays");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn home_line_file_is_private() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = dir("private");
        let path = d.join(FILE_NAME);
        keep_at(&path, &FAR, "w").unwrap();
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
        assert!(lines.keep(&FAR, "../escape").is_err());
        assert!(lines.keep(&FAR, "a/b").is_err());
        assert!(lines.keep(&FAR, "").is_err());
        lines.lines.insert(hex::encode(FAR), "../escape".into());
        assert_eq!(lines.home_for(&FAR), None, "a hand-edited path part is not a way home");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Fix round 1 (blocker) — only a folder name the game itself makes: one plain part of letters, digits,
    /// `_` and `-`; never a Windows drive-relative name, a reserved device name, a dot or a separator.
    #[test]
    fn home_line_folder_is_one_name_the_game_makes() {
        let mut lines = HomeLines { version: 1, ..Default::default() };
        for bad in ["C:other", "c:", "con", "NUL", "com1", "lpt9.txt", "a.b", ".hidden", "exp-arena", "remote_game", "a b", "\\?\\x"] {
            assert!(lines.keep(&FAR, bad).is_err(), "{bad:?} is not a world folder the game makes");
        }
        lines.keep(&FAR, "my_world-2").expect("a game-made name");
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
            let _ = tx.send(keep_at(&p, &FAR, "w").is_err());
        });
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(3)), Ok(true), "refused at once, not waited");
        drop(_held);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn home_line_table_is_bounded() {
        let mut lines = HomeLines { version: 1, ..Default::default() };
        for n in 0..(MAX_LINES as u8 + 5) {
            lines.keep(&[n; 32], "w").unwrap();
        }
        assert_eq!(lines.lines.len(), MAX_LINES);
        assert!(lines.home_for(&[MAX_LINES as u8 + 4; 32]).is_some(), "the newest is kept");
    }

    #[test]
    fn home_line_belongs_to_its_persona() {
        let root = dir("persona");
        let mine = crate::persona_store::Stores::persona_at(root.clone(), [1u8; 32]).home_lines().unwrap();
        let theirs = crate::persona_store::Stores::persona_at(root.clone(), [2u8; 32]).home_lines().unwrap();
        assert_ne!(mine, theirs);
        keep_at(&mine, &FAR, "w").unwrap();
        assert_eq!(home_at(&theirs, &FAR), None, "another persona reads none of it");
        assert_eq!(crate::persona_store::Stores::signed_out_at(root.clone()).home_lines(), None, "signed out: no file");
        let _ = std::fs::remove_dir_all(&root);
    }
}
