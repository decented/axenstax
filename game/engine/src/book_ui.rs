//! The book window (Tier 3 books): write in a Book and Quill, sign it, or read a book.
//!
//! Opened by Use with a book in either hand. What it offers is decided when it opens
//! ([`BookWindow::open`]): the writing gate (`writing::write_refusal`, the typed-chat resolver) and
//! the reader (`writing::Reader`). The window never offers a way round either: a seat that may not
//! write sees the one line saying so, and words another player wrote are replaced, for a screen
//! whose chat is off, by [`crate::writing::OTHERS_HIDDEN`].

use egui::RichText;

use crate::book::{BookData, BOOK_MAX_PAGES, PAGE_MAX_CHARS, TITLE_MAX_CHARS};
use crate::writing::{Reader, OTHERS_HIDDEN};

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
    /// Why this seat may not write, if it may not (`writing::write_refusal`).
    pub refusal: Option<&'static str>,
    /// What this screen may read.
    pub reader: Reader,
    /// Who is writing here (`writing::writer_now`).
    pub me: Option<[u8; 32]>,
    /// The writer as this reader calls them (a pet name or a short npub; "you" for one's own).
    pub writer_name: Option<String>,
    /// Why the last Sign press did nothing (no title, nothing written).
    pub sign_note: Option<&'static str>,
}

impl BookWindow {
    pub fn open(
        hand: crate::hands::Hand,
        hotbar: usize,
        refusal: Option<&'static str>,
        reader: Reader,
        me: Option<[u8; 32]>,
        writer_name: Option<String>,
    ) -> Self {
        BookWindow { hand, hotbar, page: 0, title: String::new(), refusal, reader, me, writer_name, sign_note: None }
    }

    /// Whether this window writes into `book` (else it only reads).
    pub fn writes(&self, book: &BookData) -> bool {
        self.refusal.is_none() && book.may_write(self.me.as_ref()).is_ok()
    }
}

/// What the window did this frame.
#[derive(Default, Debug)]
pub struct BookUiResult {
    pub close_requested: bool,
    /// The book was signed this frame (for the guardian copy).
    pub signed: bool,
}

/// Draw the book window over `book` (edited in place when the window writes).
pub fn show_book_window(ctx: &egui::Context, book: &mut BookData, win: &mut BookWindow) -> BookUiResult {
    let mut result = BookUiResult::default();
    let mut window_open = true;
    let writes = win.writes(book);
    let shown = win.reader.shows_book(book);
    let heading = if book.is_signed() { "Written Book" } else { "Book and Quill" };

    egui::Window::new(heading)
        .id(egui::Id::new("book_window"))
        .open(&mut window_open)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            if !shown {
                ui.label(OTHERS_HIDDEN);
                ui.add_space(8.0);
                if ui.button("Close").clicked() {
                    result.close_requested = true;
                }
                return;
            }
            if let Some(title) = book.title.as_deref() {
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
                let mut buf = book.page(win.page).to_string();
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut buf)
                        .desired_rows(8)
                        .desired_width(260.0)
                        .char_limit(PAGE_MAX_CHARS),
                );
                if resp.changed() {
                    let _ = book.write_page(win.page, &buf, win.me.as_ref());
                }
                ui.label(RichText::new(format!("{}/{PAGE_MAX_CHARS}", book.page(win.page).chars().count())).weak().size(11.0));
            } else {
                ui.add(egui::Label::new(book.page(win.page)).wrap());
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(win.page > 0, egui::Button::new("<")).clicked() {
                    win.page -= 1;
                }
                ui.label(format!("Page {} of {pages}", win.page + 1));
                if ui.add_enabled(win.page + 1 < pages, egui::Button::new(">")).clicked() {
                    win.page += 1;
                }
            });

            if writes {
                ui.add_space(8.0);
                ui.separator();
                ui.label("Sign it to finish. A signed book can be read but not changed.");
                ui.horizontal(|ui| {
                    ui.label("Title");
                    ui.add(egui::TextEdit::singleline(&mut win.title).desired_width(160.0).char_limit(TITLE_MAX_CHARS));
                });
                if ui.button("Sign").clicked() {
                    match book.sign(&win.title, win.me.as_ref()) {
                        Ok(()) => {
                            result.signed = true;
                            win.page = 0;
                        }
                        Err(why) => win.sign_note = Some(why.line()),
                    }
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

/// The guardian copy's text for a signed book: its title and pages.
pub fn copy_text(book: &BookData) -> String {
    format!("\"{}\": {}", book.title.as_deref().unwrap_or(""), book.pages.join(" / "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hands::Hand;

    const ME: [u8; 32] = [1; 32];
    const YOU: [u8; 32] = [2; 32];

    fn win(refusal: Option<&'static str>, me: Option<[u8; 32]>) -> BookWindow {
        BookWindow::open(Hand::Main, 0, refusal, Reader { blocked: refusal.is_some(), me }, me, None)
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
}
