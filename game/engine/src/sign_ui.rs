//! Sign text editor (Solo Buildout Wave 2c).
//!
//! A small egui dialog opened by right-clicking (or placing) a Sign. It edits
//! the `SignData.text` in place, clamped to `sign::SIGN_MAX_CHARS`. Mirrors the
//! `chest_ui` pattern: pure render returning a small result the caller commits
//! by closing `open_sign`.

use egui::RichText;

use crate::sign::{SignData, SIGN_MAX_CHARS};

#[derive(Default)]
pub struct SignUiResult {
    pub close_requested: bool,
}

/// Render the sign editor over a private draft (`SignDraft::data`; Tier 3 books): `sign.text` is the
/// draft, mutated as the player types (clamped to the char cap), and reaches the world only when the
/// editor closes by Done or its X ([`publish_sign`]). Returns `close_requested` then.
pub fn show_sign_dialog(
    ctx: &egui::Context,
    sign: &mut SignData,
    pos: (i32, i32, i32),
) -> SignUiResult {
    let mut result = SignUiResult::default();
    let mut window_open = true;

    crate::text_prompt::editor_window(ctx, format!("Sign ({}, {}, {})", pos.0, pos.1, pos.2))
        .open(&mut window_open)
        .show(ctx, |ui| {
            ui.label(RichText::new("Edit sign text").size(16.0).strong());
            ui.add_space(4.0);
            ui.label(if cfg!(target_os = "android") {
                "Edit your draft, then choose Done to put it on the sign."
            } else {
                "Type your message. Enter for a new line."
            });
            ui.add_space(8.0);

            // Edit a local buffer, then commit through `set_text` so the cap is
            // enforced no matter how the text arrived (typing or paste).
            let mut buf = sign.text.clone();
            let changed = if cfg!(target_os = "android") {
                crate::text_prompt::DraftField::Sign(pos).edit(ui, &mut buf)
            } else {
                ui.add(
                    egui::TextEdit::multiline(&mut buf)
                        .desired_rows(4)
                        .desired_width(220.0)
                        .char_limit(SIGN_MAX_CHARS),
                ).changed()
            };
            if changed {
                sign.set_text(&buf);
            }

            let used = sign.text.chars().count();
            ui.add_space(2.0);
            ui.label(
                RichText::new(format!("{used}/{SIGN_MAX_CHARS}"))
                    .weak()
                    .size(11.0),
            );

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

/// Tier 3 books — an open sign editor's private draft (`PlayerSlot::sign_draft`): the world's sign
/// is untouched, and no one else can read the words, until [`publish_sign`] writes them on Done.
#[derive(Clone, Debug)]
pub struct SignDraft {
    pub pos: (i32, i32, i32),
    /// The draft being typed.
    pub data: SignData,
    /// The seats and persona it opened for: it closes, unsaved, when they change.
    pub session: crate::writing::WriteSession,
}

/// Publish a sign editor's `draft` onto the world's `sign` (Done), with the gate (`refusal_now`)
/// asked again now. The text becomes `me`'s writing. Returns the guardian copy's text when the
/// words changed (the copy is queued as they become readable), `None` when nothing changed.
pub fn publish_sign(
    sign: &mut SignData,
    draft: &SignData,
    me: Option<[u8; 32]>,
    refusal_now: Option<&'static str>,
) -> Result<Option<String>, &'static str> {
    if let Some(line) = refusal_now {
        return Err(line);
    }
    if draft.text == sign.text {
        return Ok(None);
    }
    sign.set_text(&draft.text);
    sign.writer = me.map(crate::writing::Writer::Persona);
    Ok((!sign.text.trim().is_empty()).then(|| sign.text.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: [u8; 32] = [1; 32];

    /// Review findings 1 and 6 — a sign's words reach the world only when published, with the gate
    /// asked again then, and the copy comes with them (a draft typed and undone is never shown).
    #[test]
    fn a_sign_draft_reaches_the_world_only_when_published() {
        let mut sign = SignData::new();
        let mut draft = sign.clone();
        draft.set_text("rude words");
        assert!(sign.text.is_empty(), "typing changes only the draft");
        assert_eq!(publish_sign(&mut sign, &draft, Some(ME), Some(crate::writing::WRITING_OFF)), Err(crate::writing::WRITING_OFF));
        assert!(sign.text.is_empty(), "the gate closed while it was open: nothing is written");
        assert_eq!(publish_sign(&mut sign, &draft, Some(ME), None), Ok(Some("rude words".into())));
        assert_eq!((sign.text.as_str(), sign.writer), ("rude words", Some(crate::writing::Writer::Persona(ME))));
        assert_eq!(publish_sign(&mut sign, &draft, Some(ME), None), Ok(None), "unchanged: no copy");
    }
}
