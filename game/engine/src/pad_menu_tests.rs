use super::*;
use crate::screen::ViewportRect;
use crate::window_pad::PadInput;

const FIRST: Offered = Offered { first_seat: true, map: true, commands: true };

fn labels(page: PadMenu, offered: Offered) -> Vec<&'static str> {
    rows(page, offered).into_iter().map(|(label, _)| label).collect()
}

#[test]
fn only_player_one_is_offered_the_map_the_challenges_satoshi_and_the_commands() {
    assert_eq!(labels(PadMenu::Main, Offered::default()), ["Every item", "Swap hands", "Close"]);
    assert_eq!(
        labels(PadMenu::Main, FIRST),
        ["Map", "Every item", "Swap hands", "Challenges", "Call Satoshi, or send him home", "Commands", "Close"]
    );
    // A world with commands off, or someone else's world, offers none.
    assert!(!labels(PadMenu::Main, Offered { commands: false, ..FIRST }).contains(&"Commands"));
    assert!(!labels(PadMenu::Main, Offered { map: false, ..FIRST }).contains(&"Map"));
}

/// Every line offered is one the game runs, with the words it takes.
#[test]
fn every_command_offered_runs() {
    for (label, line) in COMMANDS {
        let words: Vec<&str> = line.strip_prefix('/').expect("a command").split(' ').collect();
        let (result, said) = crate::commands::test_support::run_named(words[0], &words[1..], crate::commands::OpLevel::Op);
        assert!(!matches!(result, crate::commands::CommandResult::Error(_)), "{label}: {line}: {said:?}");
    }
}

/// The whole menu with a controller alone, in a whole screen and in a quarter of one: every row can be reached and does
/// what it says, and the press that opened the menu chooses nothing.
#[test]
fn a_controller_reaches_every_row_and_a_press_chooses_the_framed_one() {
    let full = ViewportRect { x: 0, y: 0, width: 1280, height: 720 };
    let quarter = ViewportRect { x: 640, y: 360, width: 640, height: 360 };
    for (pidx, viewport) in [(0, full), (3, quarter)] {
        for page in [PadMenu::Main, PadMenu::Commands] {
            let wanted: Vec<PadChoice> = rows(page, FIRST).into_iter().map(|(_, choice)| choice).collect();
            let ctx = egui::Context::default();
            crate::egui_integration::configure_style_for(&ctx, false);
            let mut frame = |input: PadInput| {
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))),
                    ..Default::default()
                };
                let mut chosen = None;
                let _ = ctx.run_ui(raw, |ui| {
                    window_pad::offer(ui.ctx(), pidx, egui::Id::new("menu"), input);
                    if let Some(choice) = draw(ui.ctx(), &viewport, pidx, page, FIRST) {
                        chosen = Some(choice);
                    }
                });
                chosen
            };
            let press = PadInput { press: true, ..PadInput::default() };
            assert_eq!(frame(press), None, "the press that opened it");
            frame(PadInput::default());
            assert_eq!(frame(press), None, "nothing is framed yet");
            let mut got = Vec::new();
            for _ in &wanted {
                frame(PadInput { step: 1, ..PadInput::default() });
                // The row is brought into sight, then it can be pressed.
                for _ in 0..3 {
                    frame(PadInput::default());
                }
                got.extend(frame(press));
            }
            assert_eq!(got, wanted, "seat {pidx} {page:?}");
        }
    }
}
