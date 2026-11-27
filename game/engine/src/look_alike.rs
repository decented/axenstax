//! The look-alike warning (Tier 3 S10 decision 12, spec §7.4).
//!
//! If a persona's display name matches one already known (a name in the player's own contacts, or
//! one another seat on this machine already shows) but the key differs, every surface that shows
//! the name says "A different person from the <name> you know" and shows the short key. Name
//! clashes already get a key suffix in multiplayer; this builds on it and does not replace it.
//!
//! One rule, here: [`Known::clash`] (names are reduced to a skeleton, see [`skeleton`]) and
//! [`note`] (the sentence). Every surface calls [`note`] or [`Known::clash`]; none keeps its own
//! copy of the rule. The warning is for a person to read: it never refuses anything.
//!
//! A name is only ever compared with names whose key is different: the same person under the
//! same key never warns, whatever their name looks like. A skeleton that comes out empty (a name of
//! only symbols) never matches.
//!
//! No part of this module reads another persona's files: `Known` is built from the contacts the
//! player already has in hand (G2a: a sibling persona's contacts stay its own).

use crate::display_text::sanitise;

/// A persona's x-only key.
pub type Key = [u8; 32];

/// How many characters of a known name the sentence repeats.
const NAME_CHARS: usize = 32;

/// The names a player already knows, each with the key it belongs to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    rows: Vec<(Key, String)>,
}

impl Known {
    /// The names in `book` (a contact with no name adds nothing). Native only: the web build has no
    /// contacts and no surface that shows a persona's name.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_book(book: &[crate::contacts::Contact]) -> Known {
        let mut known = Known::default();
        for c in book {
            if let Some(name) = c.display_name.as_deref() {
                known.add(c.pubkey, name);
            }
        }
        known
    }

    /// Also know `name` under `key` (a seat on this machine, say).
    pub fn add(&mut self, key: Key, name: &str) {
        if !skeleton(name).is_empty() {
            self.rows.push((key, name.to_string()));
        }
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The name held for `key`, if any.
    pub fn name_of(&self, key: &Key) -> Option<&str> {
        self.rows.iter().find(|(k, _)| k == key).map(|(_, n)| n.as_str())
    }

    /// The known name that `name` (shown for `key`) looks like, when it belongs to a different key.
    /// `name` may carry the multiplayer collision tag (`Sam-ab12`) or a ` (guest)` mark: the name
    /// without it is compared too.
    pub fn clash(&self, name: &str, key: &Key) -> Option<&str> {
        let shown = candidates(name);
        if shown.is_empty() {
            return None;
        }
        self.rows
            .iter()
            .filter(|(k, _)| k != key)
            .find(|(_, known)| {
                let known = skeleton(known);
                shown.contains(&known)
            })
            .map(|(_, known)| known.as_str())
    }
}

/// The signed-in persona's contacts as a per-frame surface (the in-world inspector, the operator
/// roster) needs them: read again at most every few seconds, never every frame.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Default)]
pub struct KnownCache {
    loaded: Option<std::time::Instant>,
    known: Known,
}

#[cfg(not(target_arch = "wasm32"))]
impl KnownCache {
    const REFRESH: std::time::Duration = std::time::Duration::from_secs(5);

    /// The names this machine's current persona knows.
    pub fn get(&mut self) -> &Known {
        if self.loaded.is_none_or(|at| at.elapsed() >= Self::REFRESH) {
            self.known = Known::from_book(&crate::contacts::load_local_book());
            self.loaded = Some(std::time::Instant::now());
        }
        &self.known
    }
}

/// The sentence for a surface: "A different person from the Sam you know (npub1abcdef…wxyz)", or
/// `None` when `name` does not look like a name known under another key.
pub fn note(known: &Known, name: &str, key: &Key) -> Option<String> {
    known.clash(name, key).map(|k| sentence(k, key))
}

/// [`note`] for a name and an npub as a roster carries them (`None` for a guest or a bad npub).
pub fn note_for_npub(known: &Known, name: &str, npub: &str) -> Option<String> {
    key_of_npub(npub).and_then(|key| note(known, name, &key))
}

/// The warning sentence itself, for a clash with `known_name`.
pub fn sentence(known_name: &str, key: &Key) -> String {
    let name = sanitise(known_name, NAME_CHARS, NAME_CHARS * 4);
    format!("A different person from the {name} you know ({})", short_key(key))
}

/// `name` followed by its warning on one line, for a surface that has a single line to put it on.
pub fn with_note(name: &str, note: Option<&str>) -> String {
    match note {
        Some(n) => format!("{name} \u{2014} {n}"),
        None => name.to_string(),
    }
}

/// The key a roster's npub names.
pub fn key_of_npub(npub: &str) -> Option<Key> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let npub = npub.trim();
        if !npub.starts_with("npub1") {
            return None;
        }
        nostr::PublicKey::parse(npub).ok().map(|pk| pk.to_bytes())
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = npub;
        None
    }
}

/// "npub1abcdef…wxyz": the short key every surface shows beside a name (the same shape as the
/// admin page's). Never hex.
pub fn short_key(key: &Key) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use nostr::ToBech32;
        match nostr::PublicKey::from_slice(key).ok().and_then(|pk| pk.to_bech32().ok()) {
            Some(n) if n.chars().count() > 16 => {
                let head: String = n.chars().take(11).collect();
                let tail: String = n.chars().skip(n.chars().count() - 4).collect();
                format!("{head}\u{2026}{tail}")
            }
            Some(n) => n,
            None => "an unknown key".to_string(),
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = key;
        "an unknown key".to_string()
    }
}

/// The skeletons `name` is compared by: the name, and the name without a multiplayer collision tag
/// (`-` and four letters or digits) or a ` (guest)` mark.
fn candidates(name: &str) -> Vec<String> {
    let clean = sanitise(name, 64, 256);
    let mut out = Vec::new();
    let mut push = |s: &str| {
        let s = skeleton(s);
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    push(&clean);
    let no_guest = clean.strip_suffix("(guest)").map(str::trim_end).unwrap_or(&clean);
    push(no_guest);
    if let Some((base, tag)) = no_guest.rsplit_once('-')
        && tag.chars().count() == 4
        && tag.chars().all(|c| c.is_ascii_alphanumeric())
    {
        push(base);
    }
    out
}

/// A name reduced to what the eye reads: letters and digits only (spaces, punctuation, zero-width and
/// combining marks go), lower case, the full-width forms folded to plain ones, a few letters of other
/// scripts that are drawn like Latin ones folded to them, and the digits and pairs that pass for
/// letters (`0`, `1`, `3`, `5`, `rn`, `vv`) folded to the letters. This is one deliberately small
/// table, not a full confusables list: a miss only means no warning, a hit only means a warning.
pub fn skeleton(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let c = fold_width(c);
        if !c.is_alphanumeric() {
            continue;
        }
        for lower in c.to_lowercase() {
            out.push(fold_letter(lower));
        }
    }
    out.replace("rn", "m").replace("vv", "w")
}

/// Full-width ASCII (U+FF01 to U+FF5E) as plain ASCII.
fn fold_width(c: char) -> char {
    match c {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
        _ => c,
    }
}

fn fold_letter(c: char) -> char {
    match c {
        '0' => 'o',
        '1' | 'i' | '\u{0131}' | '\u{0456}' | '\u{04CF}' | '\u{0399}' | '\u{03B9}' => 'l',
        '3' => 'e',
        '5' => 's',
        // Cyrillic
        '\u{0430}' => 'a',
        '\u{0435}' => 'e',
        '\u{043E}' => 'o',
        '\u{0440}' => 'p',
        '\u{0441}' => 'c',
        '\u{0445}' => 'x',
        '\u{0443}' => 'y',
        '\u{043A}' => 'k',
        '\u{043C}' => 'm',
        '\u{0442}' => 't',
        '\u{043D}' => 'h',
        '\u{0432}' => 'b',
        // Greek
        '\u{03BF}' => 'o',
        '\u{03C1}' => 'p',
        '\u{03B1}' => 'a',
        '\u{03BD}' => 'v',
        '\u{03BA}' => 'k',
        '\u{03C5}' => 'u',
        _ => c,
    }
}

#[cfg(test)]
#[path = "look_alike_tests.rs"]
mod tests;
