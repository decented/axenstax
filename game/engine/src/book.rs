//! Books (Tier 3 books): a Book and Quill a player writes in, and the Written Book it becomes when
//! signed. One item, [`Item::Book`](crate::item::Item::Book), whose [`BookData`] says which.
//!
//! A book is writing that other players can read, so it sits behind the same rules as typed chat
//! and as signs (`writing.rs`): a seat may write only where its typed chat is allowed, a joined seat
//! never writes (a book's pages never cross the wire), and a reader whose chat is off does not see
//! what another player wrote. This module holds only the book's own rules: the caps, who may write
//! in it, and signing.
//!
//! * **One writer.** The first persona to write in a Book and Quill is its writer; nobody else may
//!   write in it or sign it (they may still read it, under the reading rule). So a book is never a
//!   way for two people to pass words back and forth.
//! * **Signing** gives it a title and makes it read-only, for good: a Written Book has no write path.
//! * **Caps**: [`BOOK_MAX_PAGES`] pages of at most [`PAGE_MAX_CHARS`] characters, a title of at most
//!   [`TITLE_MAX_CHARS`]. Counted in characters, so a glyph is never split. A body read from a save
//!   is clamped to the same caps ([`BookData::clamped`]).

use serde::{Deserialize, Serialize};

/// Most pages in a book.
pub const BOOK_MAX_PAGES: usize = 20;
/// Most characters on one page.
pub const PAGE_MAX_CHARS: usize = 256;
/// Most characters in a signed book's title.
pub const TITLE_MAX_CHARS: usize = 32;

/// A persona's public key, as 32 bytes (shown to players as a name or a short npub, never hex).
pub type WriterKey = [u8; 32];

/// What a book holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookData {
    /// The pages, in order. Never more than [`BOOK_MAX_PAGES`], each at most [`PAGE_MAX_CHARS`].
    pub pages: Vec<String>,
    /// Who wrote it: set by the first write, never changed after.
    pub writer: Option<WriterKey>,
    /// `Some` once signed (a Written Book): its title. A signed book is read-only.
    pub title: Option<String>,
}

/// Why a write or a signing did not happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookRefusal {
    /// The book is signed: it can be read, never written in.
    Signed,
    /// Somebody else started this book.
    NotTheWriter,
    /// Past the last page.
    NoSuchPage,
    /// A title needs at least one letter.
    NoTitle,
    /// There is nothing written to sign.
    Blank,
}

impl BookRefusal {
    /// The line a player sees.
    pub fn line(self) -> &'static str {
        match self {
            BookRefusal::Signed => "This book is signed. It can be read, not written in.",
            BookRefusal::NotTheWriter => "Only the person who started this book can write in it.",
            BookRefusal::NoSuchPage => "This book has no more pages.",
            BookRefusal::NoTitle => "Give the book a title first.",
            BookRefusal::Blank => "Write something before you sign the book.",
        }
    }
}

/// `text` cut to at most `max` characters.
fn clamp_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

impl BookData {
    /// An empty Book and Quill: what crafting makes.
    pub fn blank() -> Self {
        Self::default()
    }

    /// The stand-in a joiner's copy of a window holds for a host's book (its pages never cross the
    /// wire): no pages, no writer, and signed if the real one is.
    pub fn stand_in(signed: bool) -> Self {
        BookData { pages: Vec::new(), writer: None, title: signed.then(String::new) }
    }

    /// Whether it is a Written Book (signed, read-only).
    pub fn is_signed(&self) -> bool {
        self.title.is_some()
    }

    /// Whether nothing is written on any page.
    pub fn is_blank(&self) -> bool {
        self.pages.iter().all(|p| p.trim().is_empty())
    }

    /// Whether `who` may write in it now: unsigned, and either nothing is written yet or `who` is its
    /// writer. `who` is `None` only on the web build (no persona, nothing leaves the device); words
    /// with no writer on record are nobody's, so a persona may not take them over.
    pub fn may_write(&self, who: Option<&WriterKey>) -> Result<(), BookRefusal> {
        if self.is_signed() {
            return Err(BookRefusal::Signed);
        }
        match (self.writer.as_ref(), who) {
            (Some(w), Some(me)) if w == me => Ok(()),
            (Some(_), _) => Err(BookRefusal::NotTheWriter),
            (None, Some(_)) if !self.is_blank() => Err(BookRefusal::NotTheWriter),
            (None, _) => Ok(()),
        }
    }

    /// Put `text` on page `page` (0-based), clamped to [`PAGE_MAX_CHARS`]; earlier missing pages
    /// are added empty. The first write makes `who` the writer.
    pub fn write_page(&mut self, page: usize, text: &str, who: Option<&WriterKey>) -> Result<(), BookRefusal> {
        self.may_write(who)?;
        if page >= BOOK_MAX_PAGES {
            return Err(BookRefusal::NoSuchPage);
        }
        while self.pages.len() <= page {
            self.pages.push(String::new());
        }
        self.pages[page] = clamp_chars(text, PAGE_MAX_CHARS);
        if self.writer.is_none() && !text.trim().is_empty() {
            self.writer = who.copied();
        }
        Ok(())
    }

    /// Sign the book with `title` (trimmed, clamped to [`TITLE_MAX_CHARS`]): it becomes a Written
    /// Book and is read-only from now on. Empty trailing pages are dropped.
    pub fn sign(&mut self, title: &str, who: Option<&WriterKey>) -> Result<(), BookRefusal> {
        self.may_write(who)?;
        let title = clamp_chars(title.trim(), TITLE_MAX_CHARS);
        if title.trim().is_empty() {
            return Err(BookRefusal::NoTitle);
        }
        if self.is_blank() {
            return Err(BookRefusal::Blank);
        }
        while self.pages.last().is_some_and(|p| p.trim().is_empty()) {
            self.pages.pop();
        }
        self.title = Some(title);
        Ok(())
    }

    /// This body held to the caps (a body read from a save or built by hand).
    pub fn clamped(mut self) -> Self {
        self.pages.truncate(BOOK_MAX_PAGES);
        for p in &mut self.pages {
            if p.chars().count() > PAGE_MAX_CHARS {
                *p = clamp_chars(p, PAGE_MAX_CHARS);
            }
        }
        if let Some(t) = self.title.as_mut()
            && t.chars().count() > TITLE_MAX_CHARS
        {
            *t = clamp_chars(t, TITLE_MAX_CHARS);
        }
        self
    }

    /// How many pages the reader can turn through: at least one (a blank first page).
    pub fn page_count(&self) -> usize {
        self.pages.len().max(1)
    }

    /// Page `i`'s text, or empty.
    pub fn page(&self, i: usize) -> &str {
        self.pages.get(i).map_or("", String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: WriterKey = [1; 32];
    const YOU: WriterKey = [2; 32];

    #[test]
    fn the_first_write_makes_the_writer_and_nobody_else_may_write() {
        let mut b = BookData::blank();
        assert_eq!(b.writer, None);
        b.write_page(0, "Once upon a time", Some(&ME)).unwrap();
        assert_eq!(b.writer, Some(ME));
        assert_eq!(b.write_page(0, "mine now", Some(&YOU)), Err(BookRefusal::NotTheWriter));
        assert_eq!(b.sign("Taken", Some(&YOU)), Err(BookRefusal::NotTheWriter));
        assert_eq!(b.page(0), "Once upon a time");
        // Words with no writer on record are nobody's: a persona may not take them over.
        let unknown = BookData { pages: vec!["from somewhere".into()], writer: None, title: None };
        assert_eq!(unknown.may_write(Some(&ME)), Err(BookRefusal::NotTheWriter));
        assert_eq!(BookData::blank().may_write(Some(&ME)), Ok(()));
    }

    #[test]
    fn pages_and_characters_are_capped() {
        let mut b = BookData::blank();
        b.write_page(0, &"x".repeat(PAGE_MAX_CHARS + 40), Some(&ME)).unwrap();
        assert_eq!(b.page(0).chars().count(), PAGE_MAX_CHARS);
        b.write_page(BOOK_MAX_PAGES - 1, "last", Some(&ME)).unwrap();
        assert_eq!(b.pages.len(), BOOK_MAX_PAGES);
        assert_eq!(b.write_page(BOOK_MAX_PAGES, "one too many", Some(&ME)), Err(BookRefusal::NoSuchPage));
        // A glyph is never split.
        let mut g = BookData::blank();
        g.write_page(0, &"🪓".repeat(PAGE_MAX_CHARS + 3), Some(&ME)).unwrap();
        assert_eq!(g.page(0).chars().count(), PAGE_MAX_CHARS);
    }

    #[test]
    fn signing_makes_it_read_only_with_a_title() {
        let mut b = BookData::blank();
        assert_eq!(b.sign("Empty", Some(&ME)), Err(BookRefusal::Blank));
        b.write_page(0, "The quarry", Some(&ME)).unwrap();
        b.write_page(3, "", Some(&ME)).unwrap();
        assert_eq!(b.sign("   ", Some(&ME)), Err(BookRefusal::NoTitle));
        b.sign(&format!("  {}  ", "T".repeat(TITLE_MAX_CHARS + 5)), Some(&ME)).unwrap();
        assert!(b.is_signed());
        assert_eq!(b.title.as_ref().unwrap().chars().count(), TITLE_MAX_CHARS);
        assert_eq!(b.pages.len(), 1, "empty trailing pages dropped");
        assert_eq!(b.write_page(0, "changed", Some(&ME)), Err(BookRefusal::Signed));
        assert_eq!(b.sign("Again", Some(&ME)), Err(BookRefusal::Signed));
        assert_eq!(b.page(0), "The quarry");
    }

    #[test]
    fn a_body_from_a_save_is_held_to_the_caps() {
        let b = BookData {
            pages: vec!["y".repeat(PAGE_MAX_CHARS * 2); BOOK_MAX_PAGES + 5],
            writer: Some(ME),
            title: Some("z".repeat(100)),
        }
        .clamped();
        assert_eq!(b.pages.len(), BOOK_MAX_PAGES);
        assert!(b.pages.iter().all(|p| p.chars().count() == PAGE_MAX_CHARS));
        assert_eq!(b.title.unwrap().chars().count(), TITLE_MAX_CHARS);
    }

    #[test]
    fn a_stand_in_has_no_words_and_keeps_signed() {
        assert!(BookData::stand_in(true).is_signed());
        assert!(!BookData::stand_in(false).is_signed());
        assert!(BookData::stand_in(true).is_blank());
        assert_eq!(BookData::stand_in(true).writer, None);
    }
}
