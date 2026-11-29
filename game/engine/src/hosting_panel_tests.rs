//! The hosting panel's page (Spec B §7.7): its wording, the chat choice that only tightens, and the
//! copy lint over every line it carries. The test that the page reaches the real world's controls
//! is `hosted_server::tests::the_hosting_panel_reaches_every_built_operator_control`.

use super::*;

pub(crate) fn painted(output: &egui::FullOutput) -> Vec<String> {
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
        match shape {
            egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    output.shapes.iter().for_each(|clipped| walk(&clipped.shape, &mut out));
    out
}

/// The page drawn by its real code, as the text a frame painted.
pub(crate) fn drawn(view: Option<&HostingView>, deeds: &mut u8) -> Vec<String> {
    drawn_with(view, deeds, &mut PlanRows::default())
}

/// [`drawn`], with the Plan rows' state `plans` (read back after the frames).
pub(crate) fn drawn_with(view: Option<&HostingView>, deeds: &mut u8, plans: &mut PlanRows) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut last = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 1200.0))),
            ..Default::default()
        };
        last = painted(&ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                draw_page(ui, view, deeds, plans);
            });
        }));
    }
    last
}

fn view(chat: CommsLevel, allow: AllowView, blocked: usize) -> HostingView {
    HostingView { signin_required: true, allow, blocked, chat, closed: false }
}

#[test]
fn the_chat_choice_only_ever_tightens() {
    use CommsLevel::*;
    for current in [Blocked, Approved, Anyone] {
        for asked in [Blocked, Approved, Anyone] {
            assert!(tightened(current, asked) <= current, "{asked:?} over {current:?} never loosens");
        }
        for offered in tighter_than(current) {
            assert!(offered < current, "{offered:?} is stricter than {current:?}");
        }
    }
    assert_eq!(tighter_than(Anyone), vec![Approved, Blocked]);
    assert_eq!(tighter_than(Approved), vec![Blocked]);
    assert!(tighter_than(Blocked).is_empty(), "nothing is stricter than no chat");
    assert_eq!(tightened(Approved, Anyone), Approved, "a looser request changes nothing");
}

#[test]
fn the_page_words_an_open_world_and_a_closed_one_apart() {
    let v = |a| view(CommsLevel::Anyone, a, 0).allow_text();
    assert_eq!(v(AllowView::Open), "off (open)");
    assert_eq!(v(AllowView::Only(0)), "on, nobody listed (nobody can join)");
    assert_eq!(v(AllowView::Only(3)), "on, 3 listed");
    assert_eq!(view(CommsLevel::Anyone, AllowView::Open, 0).block_text(), "nobody blocked");
    assert_eq!(view(CommsLevel::Anyone, AllowView::Open, 2).block_text(), "2 blocked");
}

#[test]
fn the_pages_chat_buttons_are_only_the_stricter_levels() {
    for (chat, offered, not_offered) in [
        (CommsLevel::Anyone, vec!["contacts only", "no chat"], vec![]),
        (CommsLevel::Approved, vec!["no chat"], vec!["contacts only"]),
        (CommsLevel::Blocked, vec![], vec!["contacts only", "no chat"]),
    ] {
        let mut deeds = 2;
        let text = drawn(Some(&view(chat, AllowView::Open, 0)), &mut deeds);
        // The current level is the row's value; each stricter level is a button.
        let row_value = chat_text(chat);
        assert!(text.iter().any(|t| t == row_value), "{chat:?}: its value is shown: {text:?}");
        for b in offered {
            assert!(text.iter().filter(|t| *t == b).count() >= 1, "{chat:?}: a button for {b:?}: {text:?}");
        }
        for b in not_offered {
            let buttons = text.iter().filter(|t| *t == b).count();
            let is_the_value = b == row_value;
            assert_eq!(buttons, usize::from(is_the_value), "{chat:?}: no button for {b:?}: {text:?}");
        }
    }
}

#[test]
fn the_pages_lines_carry_no_money_word_and_claim_no_host_proof() {
    let mut deeds = 2;
    let mut all = Vec::new();
    for chat in [CommsLevel::Anyone, CommsLevel::Approved, CommsLevel::Blocked] {
        for allow in [AllowView::Open, AllowView::Only(0), AllowView::Only(2)] {
            let mut v = view(chat, allow, 1);
            for closed in [false, true] {
                v.closed = closed;
                all.extend(drawn(Some(&v), &mut deeds));
            }
        }
    }
    all.extend(drawn(None, &mut deeds));
    assert!(all.len() > 20, "the page drew: {all:?}");
    for text in &all {
        let money = crate::copy_lint::banned_in(text, crate::copy_lint::BANNED_MONEY_WORDS);
        assert!(money.is_empty(), "money words {money:?} in {text:?}");
        let lower = text.to_lowercase();
        for claim in ["verified host", "proves who", "proven host", "trusted host", "safe for children"] {
            assert!(!lower.contains(claim), "{text:?} claims {claim:?}");
        }
    }
}

/// Tier 3 S11 H4 (decisions 11, 12; T6) — the two Plan rows are drawn with or without the world at hand: the
/// three `plans_from_outside` choices, the refused list as two words (never hex), the entry box's button, and
/// the plain words that two words refuse broadly and that a maker can strip ancestry and an unmarked Plan
/// escapes.
#[test]
fn the_plan_rows_say_their_limits_and_show_marks_as_two_words() {
    use crate::plans_from_outside::PlansFromOutside;
    let key = crate::plan_mark::MarkKey([0x21; 32]);
    let refusal = crate::refused_marks::Refusal::Key(key);
    for view in [None, Some(view(CommsLevel::Anyone, AllowView::Open, 0))] {
        let mut rows = PlanRows { refused: vec![refusal.shown()], ..PlanRows::default() };
        let text = drawn_with(view.as_ref(), &mut 2, &mut rows);
        for line in [
            crate::plans_from_outside::LABEL,
            crate::plans_from_outside::HINT,
            crate::refused_marks::LABEL,
            crate::refused_marks::BROAD_NOTE,
            crate::refused_marks::LIMIT_NOTE,
            REFUSE,
        ]
        .into_iter()
        .chain(PlansFromOutside::ALL.map(PlansFromOutside::shown))
        {
            assert!(text.iter().any(|t| t == line), "{line:?} is drawn: {text:?}");
        }
        assert!(text.iter().any(|t| t == &crate::plan_mark::two_words(&key)), "the mark as two words: {text:?}");
        assert!(!text.iter().any(|t| t.contains(&hex::encode(key.0))), "never as hex");
        assert_eq!(rows.policy, PlansFromOutside::HOME, "a frame with no click changes nothing");
        assert!(!rows.asked);
    }
    let mut empty = PlanRows::default();
    let text = drawn_with(None, &mut 2, &mut empty);
    assert!(text.iter().any(|t| t == NONE_REFUSED));
    assert!(!text.iter().any(|t| t == crate::refused_marks::UNREAD), "no notice, no line");
    // Review m1 — the file could not be read at the first read: the panel says so.
    let mut unread = PlanRows { notice: Some(crate::refused_marks::UNREAD), ..PlanRows::default() };
    assert!(drawn_with(None, &mut 2, &mut unread).iter().any(|t| t == crate::refused_marks::UNREAD), "the notice is drawn");
}
