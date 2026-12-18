//! Tier 3 books — the client's half of writing: the sign editor and the book window, their gate,
//! and the guardian copy of what they publish. The rules are `writing.rs` (the gate, the reader,
//! the session), `book.rs` (the book's own rules), `book_ui::publish` and `sign_ui::publish_sign`.
//!
//! Both editors write a private draft. Every frame they are open the gate and the reader are asked
//! again (`writing::refusal_cached`, `writing::reader_cached`, at most a second old), and they close,
//! dropping the draft, when the gate closes or the seats or persona change (`WriteSession`). Done
//! publishes the draft, asking the gate once more, and queues the guardian copy at that moment.

use crate::hands::Hand;
use crate::item::Item;

impl crate::GameState {
    /// Why this screen may not write a sign or a book now, if it may not (the typed-chat resolver,
    /// and never on a joined seat), at most a second old.
    pub(crate) fn writing_refusal(&self) -> Option<&'static str> {
        crate::writing::refusal_cached(self.players.len(), self.tick_counter, self.joined())
    }

    /// Why a capture made on this screen keeps its given name now, if it does: the writing gate, said
    /// about a Plan. The capture dialog shows this line where the name field would be.
    pub(crate) fn plan_name_refusal(&self) -> Option<&'static str> {
        if self.joined() { Some(crate::writing::PLAN_NAME_JOINED) } else { self.writing_refusal() }
    }

    /// Whether an editor opened in `session` may go on now.
    fn writing_goes_on(&self, session: &crate::writing::WriteSession) -> bool {
        session.may_go_on(self.players.len(), crate::writing::writer_now(), self.writing_refusal())
    }

    /// Open the sign editor at `pos` for seat `pidx`, if the seat may write; else say why.
    /// Returns whether the editor opened. The draft starts with the sign's words only where this
    /// screen may read them (else blank: publishing replaces them).
    pub(crate) fn open_sign_editor(&mut self, pidx: usize, pos: (i32, i32, i32)) -> bool {
        if let Some(line) = self.writing_refusal() {
            self.refuse_joined(line);
            return false;
        }
        let reader = crate::writing::reader_cached(self.players.len(), self.tick_counter);
        let mut data = crate::sign::SignData::new();
        if let Some(s) = self.world.sign_at(pos)
            && reader.shows(s.writer.as_ref())
        {
            data.set_text(&s.text);
        }
        let session = crate::writing::WriteSession { seats: self.players.len(), me: crate::writing::writer_now() };
        self.players[pidx].open_sign = Some(pos);
        crate::text_prompt::invalidate_draft();
        self.players[pidx].sign_draft = Some(crate::sign_ui::SignDraft { pos, data, session });
        if pidx == 0 {
            self.release_cursor();
        }
        true
    }

    fn close_sign_editor(&mut self, pidx: usize) {
        self.players[pidx].open_sign = None;
        self.players[pidx].sign_draft = None;
        if pidx == 0 {
            self.capture_cursor();
        }
    }

    /// Draw seat `pidx`'s sign editor at `pos`: close it unsaved when the sign is gone or writing
    /// stopped, publish its draft on Done.
    pub(crate) fn draw_sign_editor(&mut self, pidx: usize, pos: (i32, i32, i32)) {
        let draft = self.players[pidx].sign_draft.take().filter(|d| d.pos == pos);
        let Some(mut draft) = draft.filter(|d| self.writing_goes_on(&d.session)) else {
            return self.close_sign_editor(pidx);
        };
        if self.world.sign_at(pos).is_none() {
            return self.close_sign_editor(pidx);
        }
        let result = crate::sign_ui::show_sign_dialog(&self.renderer.egui.ctx, &mut draft.data, pos);
        if !result.close_requested {
            self.players[pidx].sign_draft = Some(draft);
            return;
        }
        let refusal = self.writing_refusal();
        let me = crate::writing::writer_now();
        let published = match self.world.sign_at_mut(pos) {
            Some(sign) => crate::sign_ui::publish_sign(sign, &draft.data, me, refusal),
            None => Ok(None),
        };
        match published {
            Err(line) => self.refuse_joined(line),
            #[cfg(not(target_arch = "wasm32"))]
            Ok(Some(text)) => self.copy_chat(crate::guardian_copy::written_line("wrote a sign", &text, self.tick_counter)),
            Ok(_) => {}
        }
        self.close_sign_editor(pidx);
    }

    /// Use with a book in `hand`: open its window (to write in, or to read).
    pub(crate) fn open_book_window(&mut self, pidx: usize, hand: Hand) {
        let Some(Item::Book(book)) = self.players[pidx].held_for_use(hand).map(|s| &s.item) else { return };
        let book = book.clone();
        let me = crate::writing::writer_now();
        let reader = crate::writing::reader_cached(self.players.len(), self.tick_counter);
        let writer_name = book.writer.filter(|_| reader.shows_book(&book)).map(|w| self.writer_name(&w, me.as_ref()));
        let refusal = if book.is_signed() { None } else { self.writing_refusal() };
        let hotbar = self.players[pidx].hotbar_slot;
        let seats = self.players.len();
        self.players[pidx].open_book =
            Some(crate::book_ui::BookWindow::open(hand, hotbar, refusal, reader, me, seats, writer_name, &book));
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

    fn close_book_window(&mut self, pidx: usize) {
        self.players[pidx].open_book = None;
        if pidx == 0 {
            self.capture_cursor();
        }
    }

    /// Draw seat `pidx`'s book window over the book in its hand. It closes, its draft dropped, when
    /// the book has left that hand or writing stopped (a draft is open and the gate closed, or the
    /// seats or persona changed); Done or Sign publishes the draft.
    pub(crate) fn draw_book_window(&mut self, pidx: usize) {
        let Some(mut win) = self.players[pidx].open_book.take() else { return };
        if win.draft.is_some() && !self.writing_goes_on(&win.session) {
            return self.close_book_window(pidx);
        }
        // The reader is asked again every frame (at most a second old): a screen whose chat was
        // turned off stops seeing the words at once.
        win.reader = crate::writing::reader_cached(self.players.len(), self.tick_counter);
        if win.session.seats != self.players.len() || win.session.me != crate::writing::writer_now() {
            return self.close_book_window(pidx);
        }
        let still_held = win.hand != Hand::Main || self.players[pidx].hotbar_slot == win.hotbar;
        let book = match win.hand {
            Hand::Main => self.players[pidx].inventory.hotbar_slot(win.hotbar),
            Hand::Off => self.players[pidx].offhand.as_ref(),
        }
        .filter(|_| still_held)
        .and_then(|s| match &s.item {
            Item::Book(b) => Some((**b).clone()),
            _ => None,
        });
        let Some(book) = book else { return self.close_book_window(pidx) };
        let result = crate::book_ui::show_book_window(&self.renderer.egui.ctx, &book, &mut win);
        if !(result.close_requested || result.sign.is_some()) {
            self.players[pidx].open_book = Some(win);
            return;
        }
        let refusal = self.writing_refusal();
        let me = crate::writing::writer_now();
        let mut published = Ok(crate::book_ui::Published::Nothing);
        if let Some(draft) = win.draft.clone() {
            let slot = &mut self.players[pidx];
            let cell = match win.hand {
                Hand::Main => slot.inventory.hotbar_slot_mut(win.hotbar),
                Hand::Off => slot.offhand.as_mut(),
            };
            if let Some(Item::Book(in_hand)) = cell.map(|s| &mut s.item) {
                published = crate::book_ui::publish(&mut **in_hand, &draft, result.sign.as_deref(), me.as_ref(), refusal);
                if published.is_ok() {
                    win.draft = Some((**in_hand).clone()).filter(|b| !b.is_signed());
                }
            }
        }
        match published {
            Err(line) if result.sign.is_some() && refusal.is_none() => {
                // A Sign press that could not sign (no title, nothing written): say why, stay open.
                win.sign_note = Some(line);
                self.players[pidx].open_book = Some(win);
                return;
            }
            Err(line) => self.refuse_joined(line),
            #[cfg(not(target_arch = "wasm32"))]
            Ok(crate::book_ui::Published::Wrote(text)) => {
                self.copy_chat(crate::guardian_copy::written_line("wrote in a book", &text, self.tick_counter))
            }
            #[cfg(not(target_arch = "wasm32"))]
            Ok(crate::book_ui::Published::Signed(text)) => {
                self.copy_chat(crate::guardian_copy::written_line("signed a book", &text, self.tick_counter))
            }
            Ok(_) => {}
        }
        if result.close_requested {
            return self.close_book_window(pidx);
        }
        // Signed: the window stays open to read it.
        win.page = 0;
        win.sign_note = None;
        self.players[pidx].open_book = Some(win);
    }
}
