//! Tier 3 books — the client's half of writing: opening a book, drawing its window, the sign
//! editor's gate, and the guardian copy of a sign written or a book signed. The rules are
//! `writing.rs` (the gate, the reader) and `book.rs` (the book's own rules).

use crate::hands::Hand;
use crate::item::Item;

impl crate::GameState {
    /// Why seat `pidx` may not write a sign or a book now, if it may not (the typed-chat resolver,
    /// and never on a joined seat). Asked when a window opens.
    pub(crate) fn writing_refusal(&self) -> Option<&'static str> {
        crate::writing::write_refusal(crate::writing::chat_says_now(self.players.len()), self.joined())
    }

    /// Open the sign editor at `pos` for seat `pidx`, if the seat may write; else say why.
    /// Returns whether the editor opened.
    pub(crate) fn open_sign_editor(&mut self, pidx: usize, pos: (i32, i32, i32)) -> bool {
        if let Some(line) = self.writing_refusal() {
            self.refuse_joined(line);
            return false;
        }
        let was = self.world.sign_at(pos).map(|s| s.text.clone()).unwrap_or_default();
        self.players[pidx].open_sign = Some(pos);
        self.players[pidx].sign_text_at_open = Some((pos, was));
        if pidx == 0 {
            self.release_cursor();
        }
        true
    }

    /// After a sign editor closed (however it closed): a changed sign is a write, copied to the
    /// guardian when copy is on (GC-1).
    pub(crate) fn finish_sign_edit(&mut self, pidx: usize) {
        if self.players[pidx].open_sign.is_some() {
            return;
        }
        let Some((pos, was)) = self.players[pidx].sign_text_at_open.take() else { return };
        let Some(now) = self.world.sign_at(pos).map(|s| s.text.clone()) else { return };
        if now != was && !now.trim().is_empty() {
            #[cfg(not(target_arch = "wasm32"))]
            self.copy_chat(crate::guardian_copy::written_line("wrote a sign", &now, self.tick_counter));
        }
    }

    /// Use with a book in `hand`: open its window (to write in, or to read).
    pub(crate) fn open_book_window(&mut self, pidx: usize, hand: Hand) {
        let Some(Item::Book(book)) = self.players[pidx].held_for_use(hand).map(|s| &s.item) else { return };
        let me = crate::writing::writer_now();
        let writer_name = book.writer.map(|w| self.writer_name(&w, me.as_ref()));
        let refusal = if book.is_signed() { None } else { self.writing_refusal() };
        let reader = crate::writing::reader_now(self.players.len());
        let hotbar = self.players[pidx].hotbar_slot;
        self.players[pidx].open_book = Some(crate::book_ui::BookWindow::open(hand, hotbar, refusal, reader, me, writer_name));
        if pidx == 0 {
            self.release_cursor();
        }
    }

    /// What this reader calls the writer `w`: "you", a pet name from their own book, or a short npub.
    #[cfg(not(target_arch = "wasm32"))]
    fn writer_name(&self, w: &[u8; 32], me: Option<&[u8; 32]>) -> String {
        if me == Some(w) {
            return "you".to_string();
        }
        crate::plan_name::reader_name(&crate::contacts::load_local_book(), w)
    }

    #[cfg(target_arch = "wasm32")]
    fn writer_name(&self, _w: &[u8; 32], _me: Option<&[u8; 32]>) -> String {
        "someone".to_string()
    }

    /// Draw seat `pidx`'s book window over the book in its hand; close it when the book has left
    /// that hand.
    pub(crate) fn draw_book_window(&mut self, pidx: usize) {
        let Some(mut win) = self.players[pidx].open_book.take() else { return };
        let still_held = win.hand != Hand::Main || self.players[pidx].hotbar_slot == win.hotbar;
        let slot = &mut self.players[pidx];
        let cell = match win.hand {
            Hand::Main => slot.inventory.hotbar_slot_mut(win.hotbar),
            Hand::Off => slot.offhand.as_mut(),
        };
        let Some(stack) = cell.filter(|_| still_held) else {
            if pidx == 0 {
                self.capture_cursor();
            }
            return;
        };
        let Item::Book(book) = &mut stack.item else {
            if pidx == 0 {
                self.capture_cursor();
            }
            return;
        };
        let result = crate::book_ui::show_book_window(&self.renderer.egui.ctx, book, &mut win);
        #[cfg(not(target_arch = "wasm32"))]
        let copied = result.signed.then(|| crate::book_ui::copy_text(book));
        if result.close_requested {
            if pidx == 0 {
                self.capture_cursor();
            }
        } else {
            self.players[pidx].open_book = Some(win);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(text) = copied {
            self.copy_chat(crate::guardian_copy::written_line("signed a book", &text, self.tick_counter));
        }
    }
}
