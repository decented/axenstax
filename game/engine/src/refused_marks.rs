//! Tier 3 S11 step H4 (decision 12; B §3.6; round 3 T6) — the marks a host refuses in its own world.
//!
//! `<world dir>/refused-marks.txt` lists one mark a line, by its two words or its 64-character hex (blank lines
//! and lines starting `#` are skipped; any other line refuses nothing and is warned about). Two words refuse
//! **every** mark that shows those words (they come from 256 pairs, so other makers' marks too): the host's
//! choice, stated on the hosting panel. Hex refuses that one mark.
//!
//! A Plan is refused when its own mark **or any ancestor mark it carries** is listed. The check runs at the
//! action, against the list as it is then ([`Kept::now`] reads the file again), and before any payment: a
//! plaque copy (`GameState::take_plaque_copy`), a file open and a folio draw (`drafting::hold_admitted`). The
//! read is bounded ([`MAX_BYTES`], on the size and on the stream); a file past the bound, or one that is there
//! and cannot be read, keeps the last good list (it never clears it). A missing file is an empty list.
//!
//! Stated limit (T6): refusing descendants holds only for the ancestry a Plan carries. A maker can strip it,
//! and a Plan with no mark is never refused.
//!
//! Native only (decision 13): the web build reads no marks.
#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

use crate::plan_mark::MarkKey;
use crate::world::World;

/// The list's file, in the world's folder.
pub const FILE_NAME: &str = "refused-marks.txt";
/// The most of the file that is read (64 KiB).
pub const MAX_BYTES: u64 = 64 * 1024;
/// The plaque window's button for the host.
pub const REFUSE_THIS_MARK: &str = "Refuse this mark";
/// Said when a Plan is refused here.
pub const REFUSED_HERE: &str = "The host of this world has refused this Plan's mark.";
/// Said once a mark is added to the list.
pub const ADDED: &str = "That mark is refused in this world now.";
/// The hosting panel's entry box, when what was typed is neither.
pub const NOT_A_MARK: &str = "Type a mark's two words, or its 64-character hex.";
/// The hosting panel's row.
pub const LABEL: &str = "Refused marks";
/// The hosting panel's line when the file is there but could not be read (past its bound, or not text) and no
/// list read from it earlier is in force: nothing is refused until it is fixed (review m1).
pub const UNREAD: &str = "Your refused marks file couldn't be read, so no marks are refused.";
/// The panel's plain words (T6, decision 12).
pub const BROAD_NOTE: &str =
    "Two words refuse every mark that shows those words, not only one maker's. Hex refuses one mark.";
pub const LIMIT_NOTE: &str = "A refused mark also refuses the Plans that name it among their ancestors. A maker can strip a Plan's ancestry, and a Plan with no mark is never refused.";

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// One mark, by its key.
    Key(MarkKey),
    /// Every mark that shows these two words (lower case, one space).
    Words(String),
}

impl Refusal {
    /// Does this line refuse `key`?
    pub fn refuses(&self, key: &MarkKey) -> bool {
        match self {
            Refusal::Key(k) => k == key,
            Refusal::Words(w) => crate::plan_mark::two_words(key).to_lowercase() == *w,
        }
    }

    /// The line as the panel shows it: always two words, never hex (B §3.2).
    pub fn shown(&self) -> String {
        match self {
            Refusal::Key(k) => crate::plan_mark::two_words(k),
            Refusal::Words(w) => w.clone(),
        }
    }

    /// The line as the file holds it.
    fn line(&self) -> String {
        match self {
            Refusal::Key(k) => hex::encode(k.0),
            Refusal::Words(w) => w.clone(),
        }
    }
}

/// One line read: two words that a mark can show, or 64 hex characters. Anything else is `None`.
pub fn parse_line(line: &str) -> Option<Refusal> {
    let t = line.trim();
    if t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut key = [0u8; 32];
        hex::decode_to_slice(t, &mut key).ok()?;
        return Some(Refusal::Key(MarkKey(key)));
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    if words.len() != 2 {
        return None;
    }
    let asked = format!("{} {}", words[0], words[1]).to_lowercase();
    // Only a pair a mark can show (the Feast lists): a typo refuses nothing rather than something unforeseen.
    let shown = (0..16u8).any(|a| (0..16u8).any(|b| crate::feast::two_words(a, b).to_lowercase() == asked));
    shown.then_some(Refusal::Words(asked))
}

/// The list, as read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Refused {
    lines: Vec<Refusal>,
}

impl Refused {
    /// The list of `text`: blank lines and `#` lines skipped; a line that is neither two words nor hex is
    /// warned about by its number (never its text) and refuses nothing.
    pub fn parse(text: &str) -> Refused {
        let mut lines = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            match parse_line(t) {
                Some(r) if !lines.contains(&r) => lines.push(r),
                Some(_) => {}
                None => log::warn!("refused marks: line {} is neither two words nor a mark's hex; skipped", i + 1),
            }
        }
        Refused { lines }
    }

    /// The list as the file holds it: one line per refusal, in order (no comment, no unread line).
    pub fn to_text(&self) -> String {
        self.lines.iter().map(|r| r.line() + "\n").collect()
    }

    /// The lines, in the file's order.
    pub fn lines(&self) -> &[Refusal] {
        &self.lines
    }

    /// Does any line refuse `key`?
    pub fn refuses_key(&self, key: &MarkKey) -> bool {
        self.lines.iter().any(|r| r.refuses(key))
    }

    /// Decision 12 — is a Plan carrying `mark` and the ancestor marks `ancestors` refused here? Its own mark or
    /// any ancestor's listed refuses it; a Plan with no mark and no marked ancestor is never refused (T6).
    pub fn refuses<'a>(&self, mark: Option<&MarkKey>, ancestors: impl IntoIterator<Item = &'a MarkKey>) -> bool {
        mark.is_some_and(|k| self.refuses_key(k)) || ancestors.into_iter().any(|k| self.refuses_key(k))
    }

    /// Decision 12 — is a copy of the plaque at `cell` refused here? The plaque row's own mark key, and the
    /// ancestors carried in this world's `plan_marks` row for that key (each with the design hash its mark
    /// signed, so a parent that never reached this world is still named). No parent row is looked up.
    pub fn refuses_plaque(&self, world: &World, cell: (i32, i32, i32)) -> bool {
        world.architect_plaques.get(&cell).and_then(|p| p.mark).is_some_and(|key| self.refuses_recorded(world, key))
    }

    /// [`Self::refuses_plaque`] for a mark `key` wherever this world recorded it: a plaque's row, or a Library shelf's.
    pub fn refuses_recorded(&self, world: &World, key: MarkKey) -> bool {
        let ancestors = world.plan_tables.marks.get(&key).map(|row| row.ancestors.as_slice()).unwrap_or(&[]);
        self.refuses(Some(&key), ancestors.iter().flatten().map(|(_, m)| &m.key))
    }
}

/// `<world dir>/refused-marks.txt`.
pub fn path(world_dir: &Path) -> PathBuf {
    world_dir.join(FILE_NAME)
}

/// Why the file was not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Larger than [`MAX_BYTES`] (by its size, or by what the read found).
    TooLarge,
    /// There, but it could not be read, or it is not text.
    Unreadable,
}

/// Read the list at `path`: a missing file is an empty list; past [`MAX_BYTES`] (the size checked before the
/// read, and the read stopping one byte past it) or unreadable is a [`Problem`].
pub fn read(path: &Path) -> Result<Refused, Problem> {
    read_text(path).map(|text| Refused::parse(&text))
}

/// The file's text, bounded as [`read`] (missing: empty).
fn read_text(path: &Path) -> Result<String, Problem> {
    // S11b G3b (H3) — the one bounded read.
    let bytes = match crate::bounded::read_file(path, MAX_BYTES) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Ok(String::new()),
        Err(e) if e.kind() == std::io::ErrorKind::FileTooLarge => return Err(Problem::TooLarge),
        Err(_) => return Err(Problem::Unreadable),
    };
    String::from_utf8(bytes).map_err(|_| Problem::Unreadable)
}

/// The last good list of one world's file, read again at every action.
#[derive(Debug, Default)]
pub struct Kept {
    path: Option<PathBuf>,
    last_good: Refused,
    warned: Option<Problem>,
    /// A good list has been read from this file (so `last_good` is one, not the empty start).
    read_good: bool,
}

impl Kept {
    /// The list at `path` as it is now: read again; a [`Problem`] keeps the last good list of the same file
    /// (warned once per distinct problem). Another file (another world) starts from an empty list.
    pub fn now(&mut self, path: &Path) -> &Refused {
        if self.path.as_deref() != Some(path) {
            *self = Kept { path: Some(path.to_path_buf()), ..Kept::default() };
        }
        match read(path) {
            Ok(list) => {
                self.last_good = list;
                self.warned = None;
                self.read_good = true;
            }
            Err(problem) => {
                if self.warned.as_ref() != Some(&problem) {
                    log::warn!("refused marks: {} is {:?}; keeping the last good list", path.display(), problem);
                }
                self.warned = Some(problem);
            }
        }
        &self.last_good
    }

    /// The list as last read (for drawing a window; an action calls [`now`](Self::now)).
    pub fn last(&self) -> &Refused {
        &self.last_good
    }

    /// What the hosting panel says about the file as last read: [`UNREAD`] when it could not be read and no
    /// good list from it is in force (the first read, in this world, found it past its bound or not text), so
    /// nothing is refused; otherwise nothing.
    pub fn notice(&self) -> Option<&'static str> {
        (self.warned.is_some() && !self.read_good).then_some(UNREAD)
    }
}

/// Add `refusal` to the list at `path`, as one more line at the end of the file as it is now (the host's own
/// lines and comments kept), written durably through the world files' writer (`write_list`: the handover
/// fence, the file's mode kept); `kept` then holds the new list. A file
/// that cannot be read, or is past its bound, is never written over. Returns what to tell the host.
pub fn add(kept: &mut Kept, path: &Path, refusal: Refusal) -> Result<&'static str, &'static str> {
    const NOT_WRITTEN: &str = "The refused marks file couldn't be written, so nothing changed.";
    // S11b, S11-09 — held across the reread and the replace (a hand edit or another process adding a line at
    // the same time). The fence is asked first: a frozen world's folder gains no lock file either.
    crate::save_fence::check(path).map_err(|_| NOT_WRITTEN)?;
    let _held = crate::save::lock_beside(path).map_err(|_| NOT_WRITTEN)?;
    let mut text = read_text(path).map_err(|_| NOT_WRITTEN)?;
    if !Refused::parse(&text).lines.contains(&refusal) {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&refusal.line());
        text.push('\n');
        if text.len() as u64 > MAX_BYTES {
            return Err(NOT_WRITTEN);
        }
        write_list(path, text.as_bytes()).map_err(|_| NOT_WRITTEN)?;
    }
    kept.now(path);
    Ok(ADDED)
}

/// The list's write: through the writer the other world files use (`save::write_atomic_unique_tmp`: the
/// handover save fence, so nothing lands in a frozen world folder; the replaced file's own mode kept), then the
/// folder synced (review m3). The fence is asked first, so a frozen world's folder is not even created.
fn write_list(path: &Path, bytes: &[u8]) -> Result<(), String> {
    crate::save_fence::check(path)?;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).ok_or("no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    crate::save::write_atomic_unique_tmp(path, bytes)?;
    crate::fsync::sync_dir(dir).map_err(|e| format!("sync {}: {e}", dir.display()))
}

#[cfg(test)]
#[path = "refused_marks_tests.rs"]
mod tests;
