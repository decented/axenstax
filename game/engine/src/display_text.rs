//! One shared sanitiser for player-typed text that is drawn on a screen
//! (Plan names, plaque lines, display handles). Cross-platform: it compiles
//! for the web build too, where Plan and plaque displays live.
//!
//! The rule (Spec "Between Worlds and Safeguarding" §1 item 4): control and
//! bidirectional characters come out first, then the text is cut at a
//! character boundary so the result fits BOTH a character limit and a byte
//! limit. Nothing here ever slices a string by byte index.

/// Display lines for a Plan or a plaque (characters).
pub const LINE_MAX_CHARS: usize = 32;
/// Display lines for a Plan or a plaque (bytes).
pub const LINE_MAX_BYTES: usize = 128;

/// Is `c` one that could reorder or hide text, or that draws nothing: a control
/// character, a bidi embedding, override or isolate, a zero-width character, a
/// directional mark or the byte-order mark.
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{200B}'..='\u{200F}'   // zero-width space/joiners, LRM/RLM
            | '\u{202A}'..='\u{202E}' // bidi embeddings/overrides
            | '\u{2060}'..='\u{2069}' // word joiner ... bidi isolates
            | '\u{061C}'              // Arabic letter mark
            | '\u{FEFF}')             // BOM / zero-width no-break space
}

/// Whether `c` is one [`sanitise`] takes out (a control, bidirectional or invisible character).
pub fn is_hidden(c: char) -> bool {
    hidden(c)
}

/// `text` with hidden characters removed, trimmed, and cut at a character
/// boundary to at most `max_chars` characters and at most `max_bytes` bytes
/// (whichever is shorter), trimmed again so a cut never leaves trailing space.
pub fn sanitise(text: &str, max_chars: usize, max_bytes: usize) -> String {
    let cleaned: String = text.chars().filter(|c| !hidden(*c)).collect();
    let mut out = String::new();
    for (chars, c) in cleaned.trim().chars().enumerate() {
        if chars == max_chars || out.len() + c.len_utf8() > max_bytes {
            break;
        }
        out.push(c);
    }
    out.trim().to_string()
}

/// [`sanitise`] with the Plan and plaque display limits.
pub fn sanitise_line(text: &str) -> String {
    sanitise(text, LINE_MAX_CHARS, LINE_MAX_BYTES)
}

/// A Plan's name as this screen shows it (Tier 3 books): a Plan's name can be typed by a player, so a
/// screen whose typed chat is off (`writing::plan_names_hidden`) sees the generic
/// [`crate::writing::PLAN_LABEL`] in its place, on every display (the bag, a frame, a plaque, a toast).
pub fn plan_name(name: &str) -> String {
    if crate::writing::plan_names_hidden() {
        crate::writing::PLAN_LABEL.to_string()
    } else {
        sanitise_line(name)
    }
}

/// A typed label (an exhibit's) as this screen shows it: the Plan-name rule ([`plan_name`]), so a
/// screen whose typed chat is off sees none of it (`None`); otherwise the label, cleaned and cut to
/// a display line. Labels can come in from a file, with no writer on record (the 2026-12 security
/// review).
pub fn typed_label(label: &str) -> Option<String> {
    (!crate::writing::plan_names_hidden()).then(|| sanitise_line(label))
}

/// An author or commissioner npub as shown on a screen: sanitised FIRST
/// (hidden characters out, byte limit held), then shortened to `max` characters.
/// Never shorten before sanitising: a cut could keep hidden characters and
/// lose visible ones.
pub fn short_author(npub: &str, max: usize) -> String {
    sanitise(npub, max.min(LINE_MAX_CHARS), LINE_MAX_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_author_drops_hidden_characters_before_shortening() {
        // Hidden characters sit inside the first 12 characters; they must not
        // reach the display, nor spend its budget.
        let hostile = "npub1\u{202E}ab\ncd\u{200B}ef\u{2066}ghijklmnop";
        let shown = short_author(hostile, 12);
        assert_eq!(shown, "npub1abcdefg");
        assert!(shown.chars().all(|c| !hidden(c)), "no hidden character survives: {shown:?}");
        // A multibyte author line is cut on a character boundary.
        let wide = format!("{}{}", "a".repeat(5), "\u{3042}".repeat(10));
        assert_eq!(short_author(&wide, 12).chars().count(), 12);
        // Only hidden characters leave nothing to show.
        assert_eq!(short_author("\u{202E}\u{200F}", 12), "");
    }

    #[test]
    fn sanitise_cuts_at_a_character_boundary_within_both_limits() {
        // Hidden characters go first, so they never spend the budget.
        assert_eq!(sanitise("Buil\u{202E}der", 32, 32), "Builder");
        assert_eq!(sanitise("a\nb\u{200B}c\u{2066}d", 32, 32), "abcd");
        assert_eq!(sanitise("\u{202E}\u{200F}", 32, 32), "");
        // The character limit.
        assert_eq!(sanitise(&"x".repeat(100), 32, 128).chars().count(), 32);
        // The byte limit cuts inside no character: 20 three-byte characters
        // are 60 bytes, so a 32-byte limit keeps 10 whole characters (30).
        let wide = "\u{3042}".repeat(20);
        let cut = sanitise(&wide, 32, 32);
        assert_eq!(cut, "\u{3042}".repeat(10));
        assert!(cut.len() <= 32 && cut.chars().count() <= 32);
        // A four-byte character that would straddle the limit is dropped whole.
        let emoji = format!("{}{}", "a".repeat(30), "\u{1F600}");
        assert_eq!(sanitise(&emoji, 32, 32), "a".repeat(30));
        // Both limits hold on every prefix length of a mixed string.
        let mixed = "a\u{e9}\u{3042}\u{1F600}".repeat(12);
        for chars in 0..40 {
            for bytes in 0..60 {
                let s = sanitise(&mixed, chars, bytes);
                assert!(s.chars().count() <= chars && s.len() <= bytes, "{chars}/{bytes}: {s:?}");
                assert!(mixed.starts_with(&s), "a cut keeps a prefix");
            }
        }
        // Trimming: a cut never leaves trailing space, and leading space is free.
        assert_eq!(sanitise("  Builder  ", 32, 32), "Builder");
        assert_eq!(sanitise("ab cd", 3, 32), "ab");
        // Zero limits give nothing, never a panic.
        assert_eq!(sanitise("anything", 0, 0), "");
        // The Plan and plaque limits.
        assert_eq!(sanitise_line(&"y".repeat(200)).chars().count(), LINE_MAX_CHARS);
    }
}
