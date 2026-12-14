//! The Great Work, Library, Hearth and Gate Arch windows used by a controller alone, through the real game: the D-pad
//! frames a button, A presses it, and only the window's own seat's pad does either. The rules themselves are tested
//! without a GPU in `window_pad`.
use super::great_works_raise::{aim, both, centre, joined_site, local_raised, local_site, pin_town, work_row};
use super::plaque_window::{copies, design, tap_a, tap_b};
use super::*;
use crate::authorship::AuthorKey;
use crate::block;
use crate::item::ItemStack;
use crate::local_routing::LocalRouting;
use crate::places::state::{Cell, PlaceKey};
use crate::works::state::WorkKey;
use crate::works_ui::{BuildOffer, StoneView};
use gilrs::Button;
use glam::Vec3;

/// One press of `button` on pad `pad`, and two frames more.
pub(super) fn tap(hg: &mut HeadlessGame, pad: usize, button: Button) {
    hg.state.gamepad.button_for_test(pad, button, true);
    hg.frames(1);
    hg.state.gamepad.button_for_test(pad, button, false);
    hg.frames(2);
}

/// The words of every button in the gold frame now.
pub(super) fn framed(hg: &HeadlessGame) -> Vec<String> {
    framed_in(hg, egui::Rect::EVERYTHING)
}

/// [`framed`], in the part `area` of the screen.
pub(super) fn framed_in(hg: &HeadlessGame, area: egui::Rect) -> Vec<String> {
    fn walk(shape: &egui::Shape, clip: egui::Rect, frames: &mut Vec<egui::Rect>, texts: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Vec(all) => all.iter().for_each(|s| walk(s, clip, frames, texts)),
            egui::Shape::Rect(r) if r.stroke.color == egui::Color32::from_rgb(235, 194, 111) && clip.expand(1.0).contains_rect(r.rect) => frames.push(r.rect),
            egui::Shape::Text(t) => texts.push((t.galley.text().to_string(), t.visual_bounding_rect())),
            _ => {}
        }
    }
    let (mut frames, mut texts) = (Vec::new(), Vec::new());
    hg.state.renderer.egui.last_shapes.iter().for_each(|s| walk(&s.shape, s.clip_rect, &mut frames, &mut texts));
    frames.iter().filter(|f| area.contains(f.center())).filter_map(|f| texts.iter().find(|(_, at)| f.contains(at.center()))).map(|(t, _)| t.clone()).collect()
}

/// Step down with pad `pad`'s D-pad until `words` is framed, and back up from Done, the last, when it is above. `each`
/// runs before every step.
pub(super) fn walk_to(hg: &mut HeadlessGame, pad: usize, words: &str, mut each: impl FnMut(&mut HeadlessGame)) {
    let mut seen = Vec::new();
    let mut way = Button::DPadDown;
    for _ in 0..40 {
        each(hg);
        tap(hg, pad, way);
        let now = framed(hg);
        if now == [words.to_string()] {
            return;
        }
        if now == ["Done".to_string()] {
            way = Button::DPadUp;
        }
        seen.push(now);
    }
    panic!("never framed {words:?}: {seen:?}");
}

fn seat_one_is_of_the_place(hg: &mut HeadlessGame, key: PlaceKey) {
    hg.state.world.places.places.get_mut(&key).unwrap().members.insert(
        AuthorKey::Local(1),
        crate::places::state::Member { joined_seq: 1, joined_lived_day: 0, last_name: String::new() },
    );
}

/// Seat 1 beside seat 0's game at `at`, each on a controller of its own: pad 0 and pad 1.
fn second_seat_on_pad_one(hg: &mut HeadlessGame, at: Vec3) {
    hg.state.p1_gamepad = Some(0);
    hg.state.gamepad.pad_for_test(0);
    hg.state.gamepad.pad_for_test(1);
    assert_eq!(hg.state.add_local_seat(at), 1);
    hg.frames(2);
}

/// Player two, on a controller, opens the Cornerstone with Use, goes past the first Great Work to the second and
/// chooses it, starts its first stage, and stops it: nothing but their own pad. Player one's pad does nothing in it.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_player_two_chooses_and_builds_a_great_work_with_their_own_pad() {
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, stone, key) = local_site("pad-choose", LocalRouting::Standalone);
    seat_one_is_of_the_place(&mut hg, key);
    second_seat_on_pad_one(&mut hg, Vec3::new(stone.0 as f32 + 0.5, stone.1 as f32, stone.2 as f32 - 2.5));
    let pin = |hg: &mut HeadlessGame| pin_town(&mut hg.state.world, key);

    pin(&mut hg);
    aim(&mut hg, 1, centre(stone));
    hg.state.players[1].place_cooldown = 0;
    hg.state.gamepad.pad_for_test(1).left_trigger = 1.0;
    hg.frames(1);
    hg.state.gamepad.pad_for_test(1).left_trigger = 0.0;
    hg.frames(3);
    assert!(hg.state.players[1].open_work_stone.is_some(), "Use opened seat 1's window");
    let Some(StoneView::Choose { choices, .. }) = hg.state.work_stone_view(1) else { panic!("the list of Works") };
    let station = choices.iter().find(|c| c.id == crate::works::def::STATION).expect("listed");
    assert_ne!(choices[0].id, station.id, "not the first");
    assert_eq!(station.refusal, None, "and its site passes");

    assert_eq!(framed(&hg), Vec::<String>::new(), "nothing is framed as it opens");
    tap_a(&mut hg, 1);
    tap_a(&mut hg, 1);
    assert!(hg.state.world.works.is_empty(), "A before the D-pad chooses nothing");
    tap(&mut hg, 0, Button::DPadDown);
    assert_eq!(framed(&hg), Vec::<String>::new(), "player one's pad is not player two's");

    walk_to(&mut hg, 1, &format!("Choose {}", station.name), pin);
    tap_a(&mut hg, 0);
    assert!(hg.state.world.works.is_empty(), "nor does player one's A choose");
    pin(&mut hg);
    tap_a(&mut hg, 1);
    let at = hg.state.world.works.at_stone(stone).expect("chosen by player two's A");
    let row = hg.state.world.works.get(at).unwrap().clone();
    assert_eq!((row.id, row.stage, row.stage_anchor), (station.id, 0, None));

    // What the stage locks goes in player two's bag, and they start it.
    let Some(StoneView::Chosen { build: Some(BuildOffer::Start { label, quote, .. }), .. }) = hg.state.work_stone_view(1) else {
        panic!("the stage is offered: {:?}", hg.state.work_stone_view(1))
    };
    for (id, mut n) in quote {
        while n > 0 {
            let some = n.min(64);
            assert!(hg.state.players[1].inventory.add_item(ItemStack::new_block(id, some as u8)).is_none(), "the bag holds it");
            n -= some;
        }
    }
    walk_to(&mut hg, 1, &label, pin);
    pin(&mut hg);
    tap_a(&mut hg, 1);
    let note = hg.state.players[1].open_work_stone.as_ref().and_then(|w| w.note);
    assert!(work_row(&hg.state.world, stone).stage_anchor.is_some(), "player two's A started it: {note:?}");
    walk_to(&mut hg, 1, crate::works_ui::STOP_LABEL, pin);
    tap_a(&mut hg, 1);
    assert!(work_row(&hg.state.world, stone).stage_anchor.is_none(), "and stopped it");
    tap_b(&mut hg, 1);
    assert!(hg.state.players[1].open_work_stone.is_none());
}

/// Player two's thanks at a Work Plaque, by their own pad.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_player_two_gives_thanks_with_their_own_pad() {
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, stone, plaque, _) = local_raised("pad-thanks");
    // Player two lent a hand too: only someone on the plaque may thank from it.
    let works = &mut hg.state.world.works;
    let at = works.at_stone(stone).unwrap();
    assert!(works.grow(at, |r| r.deeds.push((crate::works::raise::DEED_AT_RAISING, 0, WorkKey::Seat(1)))));
    let beside = hg.state.players[0].player.pos + Vec3::new(1.0, 0.0, 0.0);
    second_seat_on_pad_one(&mut hg, beside);
    hg.state.open_work_plaque(1, plaque);
    hg.frames(3);
    walk_to(&mut hg, 1, "Give thanks", |_| {});
    let given = |hg: &HeadlessGame| work_row(&hg.state.world, stone).thanks.iter().filter(|t| t.from == WorkKey::Seat(1)).count();
    tap_a(&mut hg, 0);
    assert_eq!(given(&hg), 0, "player one's A gives nothing for player two");
    tap_a(&mut hg, 1);
    assert_eq!(given(&hg), 1);
    for _ in 0..3 {
        tap_a(&mut hg, 1);
    }
    assert!(hg.state.players[1].open_work_plaque.is_some(), "pressing on does nothing else");
    assert!(hg.state.players[1].armed_ribbon.is_none());
}

/// A raised Library at the site with two drawings on its shelf: its plaque, and the designs in the order shown.
fn library(tag: &str) -> (HeadlessGame, Cell, Cell, PlaceKey) {
    let (mut hg, stone, key) = local_site(tag, LocalRouting::Standalone);
    let w = &mut hg.state.world;
    let mut row = crate::works::testing::raised(key, stone);
    row.id = crate::works::def::LIBRARY;
    row.incarnation = w.places.places[&key].incarnation;
    row.sockets.truncate(2);
    // A Library has no garden, and the fixture's row is a Lighthouse's.
    row.planted.clear();
    row.grown.clear();
    let plaque = crate::works::plaque::plaque_cell(&row).expect("a plaque cell");
    w.works.pick(row).expect("the row fits");
    w.set_block(plaque.0, plaque.1, plaque.2, block::WORK_PLAQUE);
    pin_town(w, key);
    let at = crate::works::library::at_plaque(w, plaque).expect("a Library").at;
    for n in [3, 5] {
        let award = crate::plan_wash::washed(&design("A drawing", n));
        let body = crate::plan::marker(&award);
        let bytes = crate::plan_keep::bytes_for(&award, &body);
        let drawing = crate::works::library_shelf::Drawing { body, design: crate::plan_wash::design_hash(&award), mark: None, maker: None, parents: Vec::new() };
        w.plan_keep.shelve(at, drawing, bytes);
    }
    hg.state.players[0].player.pos = Vec3::new(plaque.0 as f32 + 0.5, stone.1 as f32, plaque.2 as f32 + 2.0);
    hg.frames(2);
    (hg, stone, plaque, key)
}

fn shelved(hg: &HeadlessGame, plaque: Cell) -> Vec<[u8; 32]> {
    let library = crate::works::library::at_plaque(&hg.state.world, plaque).expect("a Library");
    crate::works::library_shelf::list(&hg.state.world, &library, None).expect("open").into_iter().map(|l| l.design).collect()
}

/// The Library from its plaque: player two opens the shelf and takes a copy of the second drawing; player one takes the
/// first down, which needs the D-pad and a second press. B closes each one's own.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_library_shelf_is_used_with_each_players_own_pad() {
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, _, plaque, key) = library("pad-shelf");
    let beside = hg.state.players[0].player.pos + Vec3::new(1.0, 0.0, 0.0);
    second_seat_on_pad_one(&mut hg, beside);
    let pin = |hg: &mut HeadlessGame| pin_town(&mut hg.state.world, key);
    let before = shelved(&hg, plaque);
    assert_eq!(before.len(), 2);
    hg.state.players[1].inventory.set_slot(5, Some(super::plaque_window::paper(2)));

    hg.state.open_work_plaque(1, plaque);
    hg.frames(3);
    walk_to(&mut hg, 1, crate::works_plaque_ui::LOOK_AT_THE_SHELF, pin);
    tap_a(&mut hg, 1);
    assert!(hg.state.players[1].open_work_plaque.as_ref().is_some_and(|w| w.shelf), "the shelf is open");
    tap_a(&mut hg, 1);
    assert!(copies(&hg, 1).is_empty(), "the press that opened it, and the next, take nothing");
    walk_to(&mut hg, 1, "Take a copy", pin);
    tap(&mut hg, 1, Button::DPadDown);
    pin(&mut hg);
    tap_a(&mut hg, 1);
    let taken: Vec<_> = copies(&hg, 1).iter().map(crate::plan_wash::design_hash).collect();
    assert_eq!(taken, vec![before[1]], "the second drawing, in player two's bag");
    assert!(copies(&hg, 0).is_empty());
    tap_b(&mut hg, 1);
    assert!(hg.state.players[1].open_work_plaque.is_none(), "B closes the shelf");
    assert!(!hg.state.players[1].crafting_ui.open);

    hg.state.open_work_plaque(0, plaque);
    hg.state.players[0].open_work_plaque.as_mut().expect("open").shelf = true;
    hg.frames(3);
    walk_to(&mut hg, 0, "Take it down", pin);
    for _ in 0..4 {
        tap_a(&mut hg, 0);
    }
    assert_eq!(shelved(&hg, plaque), before, "pressing A over and over takes nothing down");
    walk_to(&mut hg, 0, "Yes, take it down", pin);
    tap_a(&mut hg, 0);
    assert_eq!(shelved(&hg, plaque), before[1..].to_vec(), "the first went");
    tap_b(&mut hg, 0);
    assert!(hg.state.players[0].open_work_plaque.is_none());
}

/// A lone keyboard player's spare pad works the Hearth's window, and its A seats nobody.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_hearth_is_left_with_a_pad_and_its_press_seats_nobody() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-pad-hearth");
    let cell = found_a_hearth_beside_seat_0(&mut hg);
    hg.state.gamepad.pad_for_test(0);
    hg.state.open_hearth_window(0, cell);
    hg.frames(3);
    tap_a(&mut hg, 0);
    assert!(hg.state.players[0].open_hearth.is_some(), "A before the D-pad does nothing");
    walk_to(&mut hg, 0, "Done", |_| {});
    tap_a(&mut hg, 0);
    assert!(hg.state.players[0].open_hearth.is_none());
    assert_eq!(hg.state.players.len(), 1, "no second player was seated");
}

/// The Gate Arch: a line set, cleared and the window left by pad.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_gate_arch_line_is_set_and_cleared_with_a_pad() {
    use crate::gate_travel_ui::{ArchPress, CLEAR_THE_LINE, SET_A_LINE};
    let mut h = super::gate_crossing::at_home("pad-arch");
    h.hg.state.press_arch(0, h.keystone, Some(ArchPress::Clear));
    h.hg.state.gamepad.pad_for_test(0);
    h.hg.state.open_arch_window(0, h.keystone);
    let _ = super::gate_crossing::painted_until(&mut h.hg.state, &[SET_A_LINE, "a pet name"]);
    tap_a(&mut h.hg, 0);
    assert!(h.hg.state.world.gates.line_at(h.keystone).is_none(), "A before the D-pad sets nothing");
    walk_to(&mut h.hg, 0, "a pet name", |_| {});
    tap_a(&mut h.hg, 0);
    assert!(h.hg.state.world.gates.line_at(h.keystone).is_some(), "the line is set");
    walk_to(&mut h.hg, 0, CLEAR_THE_LINE, |_| {});
    tap_a(&mut h.hg, 0);
    assert!(h.hg.state.world.gates.line_at(h.keystone).is_none(), "and cleared");
    tap_a(&mut h.hg, 0);
    assert!(h.hg.state.players[0].open_arch.is_some(), "Done took its place, and A does not press that");
    walk_to(&mut h.hg, 0, "Done", |_| {});
    tap_a(&mut h.hg, 0);
    assert!(h.hg.state.players[0].open_arch.is_none());
    assert_eq!(h.hg.state.players.len(), 1);
    super::gate_crossing::finish();
}

/// A joined seat's plaque window: the thanks it gives by pad is left on the server.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_joined_seat_gives_thanks_with_a_pad() {
    use crate::works::testing::{person, raised};
    const GIVER: u8 = 1;
    let (mut hg, mut server, _slot, stone) = joined_site("pad-joined-plaque", GIVER);
    let mut row = raised(PlaceKey::new(stone.0.div_euclid(16), stone.2.div_euclid(16)), stone);
    row.ribbons.clear();
    row.deeds.push((1, 1, person(3)));
    let plaque = crate::works::plaque::plaque_cell(&row).expect("a plaque cell");
    server.server.world.works.pick(row).expect("the row fits");
    both(&mut hg, &mut server, plaque, block::WORK_PLAQUE);
    hg.state.gamepad.pad_for_test(0);
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    aim(&mut hg, 0, centre(plaque));
    right_click(&mut hg);
    for _ in 0..5 {
        harness_step(&mut server, &mut hg);
    }
    assert!(hg.state.remote_client.as_ref().unwrap().work_body().is_some(), "the server's body came");
    let mut press = |hg: &mut HeadlessGame, button: Button| {
        hg.state.gamepad.button_for_test(0, button, true);
        harness_step(&mut server, hg);
        hg.state.gamepad.button_for_test(0, button, false);
        for _ in 0..3 {
            harness_step(&mut server, hg);
        }
    };
    for step in 0.. {
        assert!(step < 20, "Give thanks is reached: {:?}", framed(&hg));
        press(&mut hg, Button::DPadDown);
        if framed(&hg) == ["Give thanks".to_string()] {
            break;
        }
    }
    press(&mut hg, Button::South);
    let given = work_row(&server.server.world, stone).thanks.into_iter().filter(|t| t.from == person(GIVER)).count();
    assert_eq!(given, 1, "left on the server");
    assert_eq!(hg.state.players.len(), 1);
}
