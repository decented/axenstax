//! Trial how-to prose names the shipped keys ("right-click", "press G"). This
//! rewrites each of those phrases to the player's *current* binding for that
//! action, so a briefing never tells someone to press a key they have moved.
//! With the shipped bindings the text comes back unchanged.

use crate::keybindings::{Action, Binding, Bindings};

/// `before` + `key` + `after` in the prose names `action`'s shipped key.
const PHRASES: &[(&str, &str, &str, Action)] = &[
    ("", "RIGHT-CLICK", "", Action::Use),
    ("", "Right-click", "", Action::Use),
    ("", "right-click", "", Action::Use),
    ("", "LEFT-CLICK", "", Action::Attack),
    ("", "Left-click", "", Action::Attack),
    ("", "left-click", "", Action::Attack),
    ("(", "E", ")", Action::Inventory),
    (" ", "E", " to craft", Action::Inventory),
    ("press ", "1", "", Action::Hotbar1),
    ("key ", "1", "", Action::Hotbar1),
    ("press ", "2", "", Action::Hotbar2),
    ("press ", "G", "", Action::Grapple),
    ("then ", "G", " again", Action::Grapple),
    ("Press ", "H", "", Action::Help),
    ("Press ", "R", " to swing", Action::PaintLimbs),
    ("Press ", "Y", " to open", Action::RigStudio),
    ("", "Y", " opens Rig", Action::RigStudio),
    ("hold ", "W", "", Action::Forward),
    ("hold ", "SPACE", "", Action::Jump),
    ("Hold ", "Space", "", Action::Jump),
    ("", "Space", " to rise", Action::Jump),
];

/// `text` with every shipped-key phrase swapped for the key `bindings` now has.
pub fn follow_bindings(text: &str, bindings: &Bindings) -> String {
    let mut out = text.to_string();
    for &(before, key, after, action) in PHRASES {
        let now = bindings.binding_for(action);
        if now == action.default_binding() {
            continue;
        }
        let needle = format!("{before}{key}{after}");
        let mut label = now.hint_label();
        if key.chars().all(|c| !c.is_lowercase()) && key.len() > 1 {
            label = label.to_uppercase();
        } else if key.starts_with(char::is_lowercase) && matches!(now, Binding::Mouse(_)) {
            label = label.to_lowercase();
        }
        let replacement = format!("{before}{label}{after}");
        out = replace_whole(&out, &needle, &replacement, after.is_empty());
    }
    out
}

/// Replace `needle`, but (when `word_end`) only where it is not followed by a
/// letter or digit, so "press 1" never eats the front of "press 12".
fn replace_whole(text: &str, needle: &str, with: &str, word_end: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(needle) {
        let end = at + needle.len();
        let next = rest[end..].chars().next();
        out.push_str(&rest[..at]);
        if word_end && next.is_some_and(|c| c.is_alphanumeric()) {
            out.push_str(needle);
        } else {
            out.push_str(with);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::KeyCode;

    #[test]
    fn shipped_bindings_leave_every_briefing_untouched() {
        let b = Bindings::defaults();
        for (token, _) in crate::scenario::challenge_listing() {
            let (_, how_to) = crate::scenario::challenge_help(token);
            assert_eq!(follow_bindings(how_to, &b), how_to, "{token}");
            let (_, hint) = crate::scenario::trial_satoshi(token);
            assert_eq!(follow_bindings(hint, &b), hint, "{token}");
        }
    }

    #[test]
    fn rebinding_an_action_changes_the_briefing() {
        let mut b = Bindings::defaults();
        let text = "Place a table with RIGHT-CLICK, open your inventory (E), then hold the sword (press 1) and left-click.";
        b.rebind(Action::Use, Binding::Key(KeyCode::KeyV));
        b.rebind(Action::Inventory, Binding::Key(KeyCode::KeyI));
        b.rebind(Action::Hotbar1, Binding::Key(KeyCode::KeyZ));
        b.rebind(Action::Attack, Binding::Key(KeyCode::KeyK));
        assert_eq!(
            follow_bindings(text, &b),
            "Place a table with V, open your inventory (I), then hold the sword (press Z) and K."
        );
    }

    #[test]
    fn a_digit_prefix_is_not_eaten() {
        let mut b = Bindings::defaults();
        b.rebind(Action::Hotbar1, Binding::Key(KeyCode::KeyZ));
        assert_eq!(follow_bindings("press 12", &b), "press 12");
    }
}
