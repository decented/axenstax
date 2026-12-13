//! The book window (Tier 3 books): write in a Book and Quill, sign it, or read a book.
//!
//! Opened by Use with a book in either hand. The writing gate (`writing::write_refusal`, the
//! typed-chat resolver) and the reader (`writing::Reader`) are asked when it opens and again every
//! frame it is open (`book_game::draw_book_window`). The window never offers a way round either: a
//! seat that may not write sees the one line saying so, and words its chat would not hear are
//! replaced by [`crate::writing::OTHERS_HIDDEN`].
//!
//! Writing goes into a private draft. Only Done or Sign **publishes** it into the book in hand
//! ([`publish`]), with the gate asked again at that moment, and the guardian copy is queued with it,
//! so words another player can read have always been copied. A window that closes any other way (the
//! gate closed, the seats or persona changed, the book left the hand) drops its draft.

use egui::RichText;

use crate::book::{BookData, BookRefusal, BOOK_MAX_PAGES, PAGE_MAX_CHARS, TITLE_MAX_CHARS};
use crate::writing::{Reader, WriteSession, OTHERS_HIDDEN};

/// An open book window, kept on the player's slot (`PlayerSlot::open_book`).
#[derive(Clone, Debug)]
pub struct BookWindow {
    /// The hand the book is in.
    pub hand: crate::hands::Hand,
    /// The selected hotbar slot when it opened: a main-hand book window closes when it changes.
    pub hotbar: usize,
    /// The page shown.
    pub page: usize,
    /// The title being typed (signing).
    pub title: String,
    /// Why this seat may not write, if it may not (`writing::write_refusal`), as last asked.
    pub refusal: Option<&'static str>,
    /// What this screen may read, as last asked.
    pub reader: Reader,
    /// Who is writing here (`writing::writer_now`).
    pub me: Option<[u8; 32]>,
    /// The seats and persona it opened for: it closes when they change.
    pub session: WriteSession,
    /// The writer as this reader calls them (a pet name or a short npub; "you" for one's own).
    pub writer_name: Option<String>,
    /// Why the last Sign press did nothing (no title, nothing written).
    pub sign_note: Option<&'static str>,
    /// The private draft (a writable book only): nothing in it is readable by anyone else until
    /// [`publish`] puts it in the book.
    pub draft: Option<BookData>,
}

impl BookWindow {
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        hand: crate::hands::Hand,
        hotbar: usize,
        refusal: Option<&'static str>,
        reader: Reader,
        me: Option<[u8; 32]>,
        seats: usize,
        writer_name: Option<String>,
        book: &BookData,
    ) -> Self {
        crate::text_prompt::invalidate_draft();
        let mut win = BookWindow {
            hand,
            hotbar,
            page: 0,
            title: String::new(),
            refusal,
            reader,
            me,
            session: WriteSession { seats, me },
            writer_name,
            sign_note: None,
            draft: None,
        };
        if win.writes(book) {
            win.draft = Some(book.clone());
        }
        win
    }

    /// Whether this window writes into `book` (else it only reads).
    pub fn writes(&self, book: &BookData) -> bool {
        self.refusal.is_none() && book.may_write(self.me.as_ref()).is_ok() && self.reader.shows_book(book)
    }
}

/// What the window asks for this frame.
#[derive(Default, Debug)]
pub struct BookUiResult {
    /// Close the window (Done or its X): the draft is published first.
    pub close_requested: bool,
    /// Sign the draft with this title, then publish it.
    pub sign: Option<String>,
}

/// What publishing did: the book in hand changed, and this is the guardian copy's text.
#[derive(Debug, PartialEq, Eq)]
pub enum Published {
    /// Nothing new to publish.
    Nothing,
    /// The draft went into the book; copy this.
    Wrote(String),
    /// The draft was signed and went into the book; copy this.
    Signed(String),
}

/// Publish `draft` into `book` (Done, or Sign with `title`), with the gate (`refusal_now`) and the
/// writer (`me`) asked again now. A refused publish changes nothing. The returned text is what the
/// guardian copy carries, queued at the same moment the words become readable by anyone else.
pub fn publish(
    book: &mut BookData,
    draft: &BookData,
    title: Option<&str>,
    me: Option<&[u8; 32]>,
    refusal_now: Option<&'static str>,
) -> Result<Published, &'static str> {
    if let Some(line) = refusal_now {
        return Err(line);
    }
    book.may_write(me).map_err(|e| e.line())?;
    let mut next = draft.clone();
    if let Some(title) = title {
        next.sign(title, me).map_err(|e: BookRefusal| e.line())?;
    }
    if next == *book {
        return Ok(Published::Nothing);
    }
    // The draft must be this writer's (a draft written by anyone else is never published here).
    if next.writer.is_some() && next.writer.as_ref() != me {
        return Err(BookRefusal::NotTheWriter.line());
    }
    *book = next;
    let text = copy_text(book);
    Ok(if book.is_signed() { Published::Signed(text) } else { Published::Wrote(text) })
}

/// Draw the book window over `book` (read only: writing goes into the window's draft).
pub fn show_book_window(ctx: &egui::Context, book: &BookData, win: &mut BookWindow) -> BookUiResult {
    let mut result = BookUiResult::default();
    let mut window_open = true;
    let writes = win.draft.is_some() && win.writes(book);
    let shown = win.reader.shows_book(book);
    let heading = if book.is_signed() { "Written Book" } else { "Book and Quill" };

    crate::text_prompt::editor_window(ctx, heading)
        .id(egui::Id::new("book_window"))
        .open(&mut window_open)
        .show(ctx, |ui| {
            if !shown {
                ui.label(OTHERS_HIDDEN);
                ui.add_space(8.0);
                if ui.button("Close").clicked() {
                    result.close_requested = true;
                }
                return;
            }
            let shown_book = if writes { win.draft.as_ref().unwrap_or(book) } else { book };
            if let Some(title) = shown_book.title.as_deref() {
                ui.label(RichText::new(crate::display_text::sanitise_line(title)).size(16.0).strong());
            }
            if let Some(name) = win.writer_name.as_deref() {
                ui.label(RichText::new(format!("Written by {name}.")).weak());
            }
            if let Some(line) = win.refusal.filter(|_| !book.is_signed()) {
                ui.label(RichText::new(line).weak());
            } else if !book.is_signed()
                && let Err(why) = book.may_write(win.me.as_ref())
            {
                ui.label(RichText::new(why.line()).weak());
            }
            ui.add_space(6.0);

            let pages = if writes { BOOK_MAX_PAGES } else { book.page_count() };
            win.page = win.page.min(pages - 1);
            if writes {
                let me = win.me;
                let page = win.page;
                let draft = win.draft.as_mut().expect("writes has a draft");
                let mut buf = draft.page(page).to_string();
                let changed = if cfg!(target_os = "android") {
                    crate::text_prompt::DraftField::BookPage(page).edit(ui, &mut buf)
                } else {
                    ui.add(
                        egui::TextEdit::multiline(&mut buf)
                            .desired_rows(8)
                            .desired_width(260.0)
                            .char_limit(PAGE_MAX_CHARS),
                    ).changed()
                };
                if changed {
                    let _ = draft.write_page(page, &buf, me.as_ref());
                }
                ui.label(RichText::new(format!("{}/{PAGE_MAX_CHARS}", draft.page(page).chars().count())).weak().size(11.0));
            } else {
                ui.add(egui::Label::new(book.page(win.page)).wrap());
            }

            ui.add_space(6.0);
            let turn = |mark| egui::Button::new(mark).min_size(egui::Vec2::splat(44.0));
            let page = win.page;
            ui.horizontal(|ui| {
                if ui.add_enabled(page > 0, turn("<")).clicked() {
                    win.page -= 1;
                }
                ui.label(format!("Page {} of {pages}", page + 1));
                if ui.add_enabled(page + 1 < pages, turn(">")).clicked() {
                    win.page += 1;
                }
            });
            if page != win.page {
                crate::text_prompt::invalidate_draft();
                ui.scroll_to_cursor(Some(egui::Align::Max));
            }

            if writes {
                ui.add_space(8.0);
                ui.separator();
                ui.label("Sign it to finish. A signed book can be read but not changed.");
                if cfg!(target_os = "android") {
                    crate::text_prompt::DraftField::BookTitle.edit(ui, &mut win.title);
                } else {
                    ui.horizontal(|ui| {
                        ui.label("Title");
                        ui.add(egui::TextEdit::singleline(&mut win.title).desired_width(160.0).char_limit(TITLE_MAX_CHARS));
                    });
                }
                if ui.button("Sign").clicked() {
                    result.sign = Some(win.title.clone());
                }
                if let Some(note) = win.sign_note {
                    ui.label(RichText::new(note).weak());
                }
            }
            ui.add_space(8.0);
            if ui.button("Done").clicked() {
                result.close_requested = true;
            }
        });

    if !window_open {
        result.close_requested = true;
    }
    result
}

/// The guardian copy's text for a book: its title (once signed) and pages.
pub fn copy_text(book: &BookData) -> String {
    match book.title.as_deref() {
        Some(title) => format!("\"{}\": {}", title, book.pages.join(" / ")),
        None => book.pages.join(" / "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hands::Hand;

    const ME: [u8; 32] = [1; 32];
    const YOU: [u8; 32] = [2; 32];

    fn win(refusal: Option<&'static str>, me: Option<[u8; 32]>) -> BookWindow {
        let reader = if refusal.is_some() { Reader::blocked(me) } else { Reader::open(me) };
        BookWindow::open(Hand::Main, 0, refusal, reader, me, 1, None, &BookData::blank())
    }

    #[test]
    fn a_window_writes_only_past_the_gate_and_only_for_the_writer() {
        let mut b = BookData::blank();
        assert!(win(None, Some(ME)).writes(&b));
        assert!(!win(Some(crate::writing::WRITING_OFF), Some(ME)).writes(&b), "the gate");
        assert!(!win(Some(crate::writing::WRITING_JOINED), Some(ME)).writes(&b), "a joined seat");
        b.write_page(0, "hello", Some(&ME)).unwrap();
        assert!(!win(None, Some(YOU)).writes(&b), "another persona reads only");
        b.sign("Hi", Some(&ME)).unwrap();
        assert!(!win(None, Some(ME)).writes(&b), "signed is read-only");
    }

    #[test]
    fn the_copy_names_the_title_and_pages() {
        let mut b = BookData::blank();
        b.write_page(0, "one", Some(&ME)).unwrap();
        b.write_page(1, "two", Some(&ME)).unwrap();
        b.sign("Tale", Some(&ME)).unwrap();
        assert_eq!(copy_text(&b), "\"Tale\": one / two");
    }

    /// Review finding 6 — writing is a private draft until Done or Sign publishes it, and the copy
    /// is made at that moment, whatever the book holds.
    #[test]
    fn a_draft_is_private_until_published_and_the_copy_comes_with_it() {
        let mut book = BookData::blank();
        let w = BookWindow::open(Hand::Main, 0, None, Reader::open(Some(ME)), Some(ME), 1, None, &book);
        let mut draft = w.draft.clone().expect("a writable book opens a draft");
        draft.write_page(0, "meet me at the well", Some(&ME)).unwrap();
        assert!(book.is_blank(), "typing changes only the draft");
        assert_eq!(publish(&mut book, &draft, None, Some(&ME), None), Ok(Published::Wrote("meet me at the well".into())));
        assert_eq!(book.page(0), "meet me at the well", "Done puts it in the book");
        assert_eq!(publish(&mut book, &draft, None, Some(&ME), None), Ok(Published::Nothing), "nothing new, no copy");
        let signed = publish(&mut book, &draft, Some("Note"), Some(&ME), None).unwrap();
        assert_eq!(signed, Published::Signed("\"Note\": meet me at the well".into()));
        assert!(book.is_signed());
    }

    /// Review finding 1 — the gate is asked again when the draft is published.
    #[test]
    fn a_publish_after_the_gate_closed_changes_nothing() {
        let mut book = BookData::blank();
        let mut draft = book.clone();
        draft.write_page(0, "hello", Some(&ME)).unwrap();
        assert_eq!(publish(&mut book, &draft, None, Some(&ME), Some(crate::writing::WRITING_OFF)), Err(crate::writing::WRITING_OFF));
        assert!(book.is_blank());
        assert!(publish(&mut book, &draft, None, Some(&YOU), None).is_err(), "another persona cannot publish it");
        assert!(book.is_blank());
    }

    /// Review finding 1 — a window whose reader no longer hears the writer does not write either.
    #[test]
    fn a_window_does_not_write_a_book_its_reader_may_not_read() {
        let mut b = BookData::blank();
        b.write_page(0, "x", None).unwrap();
        let w = BookWindow::open(Hand::Main, 0, None, Reader::blocked(None), None, 1, None, &b);
        assert!(!w.writes(&b) && w.draft.is_none());
    }
}
