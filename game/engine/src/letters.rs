//! Tier 3 S13 (B §5.6, decision 09 option A) — letters: a host's 30-day pass into one world for one person
//! who is not the host's contact.
//!
//! A letter is a **host-side pass**, not a signed claim: the host keeps `<world dir>/letters.json` (the
//! persona, the name it was written to, when, until when) on its own machine, and nothing is signed or sent.
//! The host already verifies who a rider is at every join (kind 21236), so a letter is checked by persona
//! exactly where contacts are checked:
//! - at the online door (`online_admission::admit`: `AdmitReason::ByLetter`, after household approval, as an
//!   invite is);
//! - on the host's line list (`gates_host`): a letter holder may be named by a Gate line here, so they can
//!   ride in (D6) and see that line's lamp lit.
//!
//! Tearing a letter up removes its row; the next read refuses them, and a book push takes them off the
//! session's allowlist (so a seated holder is sent out, as a dropped contact is). A letter lapses after
//! [`LETTER_DAYS`] days. Writing one needs the host's `TravelBeyondContacts` grant (§7.5), asked at the press.
//!
//! **Visas are not built** (decision 09): a letter names one world's host, and no host honours another's.
//! The file names people, so it stays in the world's folder on this machine: a fork does not copy it (the
//! fork's allow-list) and world export never reads it. Letters only widen who may come in, so a file that is
//! missing, past its bound or unreadable holds no letters (fail closed). Native only.
#![cfg(not(target_arch = "wasm32"))]

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file, in the world's folder.
pub const FILE_NAME: &str = "letters.json";
/// The most of the file that is read (64 KiB).
pub const MAX_BYTES: u64 = 64 * 1024;
/// How long a letter lasts.
pub const LETTER_DAYS: u64 = 30;
const DAY_SECS: u64 = 86_400;
/// The most letters one world keeps (a new one past it is refused).
pub const MAX_LETTERS: usize = 64;
/// The longest name kept with a letter (characters).
const MAX_NAME_CHARS: usize = 32;

/// The arch window's heading and lines (player copy).
pub const LETTERS: &str = "Letters";
pub const LETTERS_ABOUT: &str = "A letter lets someone who isn't your contact ride in to this world for 30 days.";
pub const WRITE_A_LETTER: &str = "Write a letter to {}";
pub const TEAR_UP: &str = "Tear up";
/// A letter's row: `{name}` and `{days}`.
pub const HOLDS_A_LETTER: &str = "{name}: {days} days left";
pub const NO_LETTERS: &str = "No letters yet.";
/// Writing letters is not granted to this player (`TravelBeyondContacts`).
pub const LETTERS_OFF: &str = "Writing letters needs a grown-up's yes on this computer.";
/// The file could not be written.
pub const NOT_WRITTEN: &str = "The letter couldn't be written, so nothing changed.";
/// Already [`MAX_LETTERS`].
pub const TOO_MANY: &str = "This world has as many letters as it can keep. Tear one up first.";

/// One letter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Letter {
    /// The holder's persona, x-only, as 64 hex characters.
    pub persona: String,
    /// What the host called them when it was written (their roster name), for the host's own list.
    #[serde(default)]
    pub name: String,
    pub issued_at: u64,
    pub expires_at: u64,
}

impl Letter {
    /// The holder's persona key (`None`: a row that is not one).
    pub fn key(&self) -> Option<[u8; 32]> {
        hex::decode(&self.persona).ok().and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
    }

    /// Open at `now` (unix seconds).
    pub fn live(&self, now: u64) -> bool {
        now <= self.expires_at && self.key().is_some()
    }

    /// Whole days left at `now`, rounded up (0 once lapsed).
    pub fn days_left(&self, now: u64) -> u64 {
        self.expires_at.saturating_sub(now).div_ceil(DAY_SECS)
    }
}

/// One world's letters.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Letters {
    pub version: u32,
    #[serde(default)]
    pub letters: Vec<Letter>,
}

impl Letters {
    /// The open letters at `now`.
    pub fn live(&self, now: u64) -> impl Iterator<Item = &Letter> {
        self.letters.iter().filter(move |l| l.live(now))
    }

    /// The personas holding an open letter at `now`.
    pub fn holders(&self, now: u64) -> Vec<[u8; 32]> {
        let mut out: Vec<[u8; 32]> = self.live(now).filter_map(Letter::key).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Whether `persona` holds an open letter at `now`.
    pub fn holds(&self, persona: &[u8; 32], now: u64) -> bool {
        self.live(now).any(|l| l.key().as_ref() == Some(persona))
    }

    /// The open letter `persona` holds at `now`.
    pub fn letter_of(&self, persona: &[u8; 32], now: u64) -> Option<&Letter> {
        self.live(now).find(|l| l.key().as_ref() == Some(persona))
    }

    /// Write (or write again, for a fresh 30 days) a letter to `persona`, called `name`. Lapsed rows go.
    pub fn write(&mut self, persona: &[u8; 32], name: &str, now: u64) -> Result<(), &'static str> {
        let key = hex::encode(persona);
        // By key, as admission compares (the 2026-12 security review, B9): a hand-written upper-case row is the same person.
        self.letters.retain(|l| l.live(now) && l.key().as_ref() != Some(persona));
        if self.letters.len() >= MAX_LETTERS {
            return Err(TOO_MANY);
        }
        let name: String = name.chars().filter(|c| !c.is_control()).take(MAX_NAME_CHARS).collect();
        self.letters.push(Letter { persona: key, name, issued_at: now, expires_at: now + LETTER_DAYS * DAY_SECS });
        Ok(())
    }

    /// Tear up `persona`'s letter (and drop lapsed rows). Whether one was open.
    pub fn tear_up(&mut self, persona: &[u8; 32], now: u64) -> bool {
        let had = self.holds(persona, now);
        self.letters.retain(|l| l.live(now) && l.key().as_ref() != Some(persona));
        had
    }
}

/// The world's file.
pub fn path(world_dir: &Path) -> PathBuf {
    world_dir.join(FILE_NAME)
}

/// The file for the world folder named `folder`.
pub fn path_for_world(folder: &str) -> PathBuf {
    path(&crate::save::world_dir(folder))
}

/// The letters at `path`. A missing file is none; a file past its bound, unreadable or not a letters file
/// is `Err` (and the callers that admit read it as none: letters only widen).
pub fn read(path: &Path) -> Result<Letters, String> {
    let bytes = match crate::bounded::read_file(path, MAX_BYTES) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Ok(Letters::default()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut letters: Letters = serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    if letters.version != 1 {
        return Err(format!("{}: version {}", path.display(), letters.version));
    }
    letters.canonicalise(now_secs());
    Ok(letters)
}

impl Letters {
    /// What the game would have written (the 2026-12 security review, B9): every row's persona as lower-case
    /// hex, and no row that is not a key, that repeats an earlier row's key, or that lasts longer than
    /// [`LETTER_DAYS`]. A hand-edited file cannot hold a letter that never lapses.
    ///
    /// A row issued in the future (written while this computer's clock ran ahead, then put right) is not
    /// dropped (the final security review, L7): its issue time is clamped to now and it lapses no later than
    /// [`LETTER_DAYS`] from now, so the holder is still let in and the letter still cannot outlast its days.
    fn canonicalise(&mut self, now: u64) {
        let mut seen = std::collections::HashSet::new();
        self.letters.retain_mut(|l| {
            let Some(key) = l.key() else { return false };
            if !seen.insert(key) {
                return false;
            }
            if l.expires_at > l.issued_at.saturating_add(LETTER_DAYS * DAY_SECS) {
                return false;
            }
            if l.issued_at > now {
                l.issued_at = now;
                l.expires_at = l.expires_at.min(now.saturating_add(LETTER_DAYS * DAY_SECS));
            }
            l.persona = hex::encode(key);
            true
        });
    }
}

/// The personas holding an open letter at `path` at `now`; none when it cannot be read (fail closed).
pub fn holders_at(path: &Path, now: u64) -> Vec<[u8; 32]> {
    match read(path) {
        Ok(letters) => letters.holders(now),
        Err(why) => {
            log::warn!("letters: {why}; no letter admits anyone until it is fixed");
            Vec::new()
        }
    }
}

/// Change the letters at `path` under the folder's lock (read, `change`, write). A file that cannot be read
/// is not overwritten.
pub fn change(path: &Path, change: impl FnOnce(&mut Letters) -> Result<(), &'static str>) -> Result<(), &'static str> {
    crate::save_fence::check(path).map_err(|_| NOT_WRITTEN)?;
    let _held = crate::save::lock_beside(path).map_err(|_| NOT_WRITTEN)?;
    let mut letters = read(path).map_err(|_| NOT_WRITTEN)?;
    letters.version = 1;
    change(&mut letters)?;
    let bytes = serde_json::to_vec_pretty(&letters).map_err(|_| NOT_WRITTEN)?;
    write_file(path, &bytes).map_err(|why| {
        log::warn!("letters: {why}");
        NOT_WRITTEN
    })
}

/// Through the writer the other world files use (also S12c's home lines, `home_lines`) (`save::write_atomic_unique_tmp`: the save fence), private
/// to this user, then the folder synced.
///
/// Review (major): the temporary file is created private (0600 on Unix) before any byte is written, so
/// no name or key is ever readable by another user, then synced and renamed over the file.
pub(crate) fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write as _;
    crate::save_fence::check(path)?;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).ok_or("no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let name = path.file_name().map_or_else(|| FILE_NAME.into(), |n| n.to_string_lossy());
    let tmp = dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), now_nanos()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let written = (|| -> Result<(), String> {
        let mut f = crate::fsync::open_written(&mut options, &tmp).map_err(|e| format!("create {}: {e}", tmp.display()))?;
        f.write_all(bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
        crate::fsync::sync_written(&f).map_err(|e| format!("sync {}: {e}", tmp.display()))?;
        crate::save_fence::check(path)?;
        std::fs::rename(&tmp, path).map_err(|e| format!("rename {}: {e}", path.display()))
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written?;
    crate::fsync::sync_dir(dir).map_err(|e| format!("sync {}: {e}", dir.display()))
}

fn now_nanos() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())
}

/// Whether the persona signed in on this machine may write letters now: the household's
/// `TravelBeyondContacts` grant for them (§7.5; off for everyone until an admin grants it), read from the
/// files at the question.
pub fn may_write_now() -> bool {
    use crate::capability::{Capability, PlayerRef, PolicyCtx};
    let mut store = crate::admin::HouseholdStore::open(crate::admin::AdminPaths::for_this_machine());
    let h = store.household();
    let me = crate::save::current_owner_pubkey()
        .and_then(|hex| hex::decode(hex).ok())
        .and_then(|b| nostr::PublicKey::from_slice(&b).ok())
        .map_or(PlayerRef::NoPersona, PlayerRef::Persona);
    crate::capability::can(&me, Capability::TravelBeyondContacts, &PolicyCtx { household: h, now: now_secs(), operator_allows: true })
}

/// Unix seconds now.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAROL: [u8; 32] = [3u8; 32];
    const DAN: [u8; 32] = [4u8; 32];

    #[test]
    fn a_letter_lasts_thirty_days_and_then_admits_nobody() {
        let mut l = Letters::default();
        l.write(&CAROL, "Carol", 1_000).unwrap();
        assert!(l.holds(&CAROL, 1_000));
        assert!(l.holds(&CAROL, 1_000 + 30 * DAY_SECS));
        assert!(!l.holds(&CAROL, 1_000 + 30 * DAY_SECS + 1));
        assert!(!l.holds(&DAN, 1_000));
        assert_eq!(l.letter_of(&CAROL, 1_000).unwrap().days_left(1_000), 30);
        assert_eq!(l.holders(1_000), vec![CAROL]);
    }

    #[test]
    fn writing_again_renews_and_tearing_up_removes() {
        let mut l = Letters::default();
        l.write(&CAROL, "Carol", 1_000).unwrap();
        l.write(&CAROL, "Carol", 2_000).unwrap();
        assert_eq!(l.letters.len(), 1);
        assert_eq!(l.letters[0].expires_at, 2_000 + 30 * DAY_SECS);
        assert!(l.tear_up(&CAROL, 2_000));
        assert!(!l.holds(&CAROL, 2_000));
        assert!(!l.tear_up(&CAROL, 2_000));
    }

    #[test]
    fn a_world_keeps_at_most_its_letters_and_lapsed_rows_make_room() {
        let mut l = Letters::default();
        for i in 0..MAX_LETTERS {
            l.write(&[i as u8 + 10; 32], "x", 0).unwrap();
        }
        assert_eq!(l.write(&CAROL, "Carol", 0), Err(TOO_MANY));
        assert!(l.write(&CAROL, "Carol", 30 * DAY_SECS + 1).is_ok(), "the lapsed ones went");
        assert_eq!(l.letters.len(), 1);
    }

    /// The 2026-12 security review, B9: a hand-written upper-case row is torn up, not left admitting.
    #[test]
    fn tear_up_removes_an_upper_case_row() {
        // A key whose hex has letters, so upper case differs from what the game writes.
        const CAROL: [u8; 32] = [0xab; 32];
        let mut l = Letters::default();
        l.letters.push(Letter {
            persona: hex::encode(CAROL).to_uppercase(),
            name: "Carol".into(),
            issued_at: 1_000,
            expires_at: 1_000 + DAY_SECS,
        });
        assert!(l.holds(&CAROL, 1_000), "admission decodes the key");
        assert!(l.tear_up(&CAROL, 1_000));
        assert!(!l.holds(&CAROL, 1_000), "and the row is gone");
        assert!(l.holders(1_000).is_empty());

        l.letters.push(Letter { persona: hex::encode(CAROL).to_uppercase(), name: "C".into(), issued_at: 0, expires_at: DAY_SECS });
        l.write(&CAROL, "Carol", 10).unwrap();
        assert_eq!(l.letters.len(), 1, "writing again replaces the upper-case row");
    }

    /// The 2026-12 security review, B9: a row lasting past [`LETTER_DAYS`], repeating a key or naming no key is
    /// dropped as the file is read, and every row comes back in lower-case hex.
    #[test]
    fn a_row_past_thirty_days_is_dropped_on_read() {
        let dir = std::env::temp_dir().join(format!("axenstax-letters-canon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now = now_secs();
        let row = |k: [u8; 32], issued_at: u64, expires_at: u64| Letter { persona: hex::encode(k), name: String::new(), issued_at, expires_at };
        let mut upper = row(CAROL, now - 10, now + DAY_SECS);
        upper.persona = upper.persona.to_uppercase();
        let file = Letters {
            version: 1,
            letters: vec![
                upper,
                row(CAROL, now - 5, now + 2 * DAY_SECS),
                row(DAN, now - 10, now - 10 + 400 * DAY_SECS),
                Letter { persona: "not a key".into(), name: String::new(), issued_at: now, expires_at: now + 1 },
            ],
        };
        std::fs::write(path(&dir), serde_json::to_vec(&file).unwrap()).unwrap();
        let back = read(&path(&dir)).unwrap();
        assert_eq!(back.letters.len(), 1, "{:?}", back.letters);
        assert_eq!(back.letters[0].persona, hex::encode(CAROL), "kept once, in lower case");
        assert!(!back.holds(&DAN, now), "a 400-day letter is not live after read");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The final security review, L7: a letter written while the clock ran ahead, read after it was put right,
    /// still admits its holder. Its issue time is clamped to now and it lapses no later than [`LETTER_DAYS`]
    /// from now.
    #[test]
    fn a_letter_issued_in_the_future_is_clamped_to_now() {
        let now = 1_000_000_000;
        let ahead = now + 10 * DAY_SECS;
        let mut l = Letters {
            version: 1,
            letters: vec![Letter {
                persona: hex::encode(CAROL),
                name: "Carol".into(),
                issued_at: ahead,
                expires_at: ahead + LETTER_DAYS * DAY_SECS,
            }],
        };
        l.canonicalise(now);
        assert_eq!(l.letters.len(), 1, "the row is kept");
        assert_eq!(l.letters[0].issued_at, now, "issued now");
        assert_eq!(l.letters[0].expires_at, now + LETTER_DAYS * DAY_SECS, "and no longer than its days from now");
        assert!(l.holds(&CAROL, now), "the holder is let in");
        assert!(!l.holds(&CAROL, now + LETTER_DAYS * DAY_SECS + 1), "and the letter still lapses");
    }

    #[test]
    fn a_name_is_bounded_and_has_no_control_characters() {
        let mut l = Letters::default();
        l.write(&CAROL, &format!("Ca\nrol{}", "x".repeat(100)), 0).unwrap();
        assert!(!l.letters[0].name.contains('\n'));
        assert_eq!(l.letters[0].name.chars().count(), MAX_NAME_CHARS);
    }

    #[test]
    fn the_file_round_trips_and_a_bad_file_admits_nobody() {
        let dir = std::env::temp_dir().join(format!("axenstax-letters-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = path(&dir);
        assert!(holders_at(&p, 0).is_empty(), "no file, no letters");
        change(&p, |l| l.write(&CAROL, "Carol", 0)).unwrap();
        assert_eq!(holders_at(&p, 0), vec![CAROL]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
        change(&p, |l| {
            l.tear_up(&CAROL, 0);
            Ok(())
        })
        .unwrap();
        assert!(holders_at(&p, 0).is_empty());
        std::fs::write(&p, b"not json").unwrap();
        assert!(holders_at(&p, 0).is_empty(), "unreadable: nobody");
        assert_eq!(change(&p, |l| l.write(&CAROL, "Carol", 0)), Err(NOT_WRITTEN), "a bad file is not overwritten");
        std::fs::write(&p, br#"{"version":2,"letters":[]}"#).unwrap();
        assert!(read(&p).is_err(), "another version is not this one");
    }
}
