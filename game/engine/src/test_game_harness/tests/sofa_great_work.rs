//! Two people on one sofa raise a Great Work, from the Cornerstone to the plaque, through the real game: Episode 4 of
//! `docs/missions/latest.md` with both players on controllers. The world is made and reopened from Home with a pad,
//! player two drops in with A, and every block, window, Keystone and hold is a press on the player's own pad.
//!
//! Set by hand: a level site with a grown Town round it (`works_raise::town_site`), what is in each bag, where each
//! player stands and looks, and the clock. The Town's numbers are pinned each tick, as it is hours of play to earn.
use super::controller::open_first_world;
use super::great_works_raise::{aim, centre, pin_town, town_site, work_row};
use super::plaque_window::shown_all;
use super::window_pads::framed_in;
use super::*;
use crate::block;
use crate::gamepad::GamepadSystem;
use crate::item::{Item, ItemStack};
use crate::menu::{MenuDialog, MenuState};
use crate::places::state::{Cell, PlaceKey};
use crate::works::build::{StartRefusal, DEED_LAID};
use crate::works::pick::DEED_CHOSE;
use crate::works::raise::DEED_AT_RAISING;
use crate::works::site::SiteRefusal;
use crate::works::sockets::{DEED_SET_KEYSTONE, SOMEONE_ELSE};
use crate::works::state::{Setter, Thanks, WorkKey, SIZE_FULL};
use crate::works::{def, plaque};
use crate::works_plaque_game::{HUNG_TOAST, THANKED_NOTE};
use crate::works_ui::{BuildOffer, StoneView, STOP_LABEL};
use gilrs::Button::{self, DPadDown, DPadUp, East, LeftTrigger2, RightThumb, South, Start};
use glam::Vec3;
use std::time::{Duration, Instant};

/// What Episode 4 says they bring, over the whole build. In a Town the stone and the wood cost nothing.
const BRING: [(block::BlockId, u32); 3] = [(block::SANDSTONE, 64), (block::GLASS, 60), (block::WALLPAPER_BLUE, 35)];

struct Sofa {
    hg: HeadlessGame,
    stone: Cell,
    key: PlaceKey,
}

impl Sofa {
    /// `n` ticks, each in a frame of its own, on a clock the test holds; the Town stays a Town.
    fn step(&mut self, n: u32) {
        let before = self.hg.state.tick_counter;
        for _ in 0..n {
            pin_town(&mut self.hg.state.world, self.key);
            self.hg.state.play_timing.test_now = Some(self.hg.state.last_tick + Duration::from_millis(50));
            self.hg.frames(1);
        }
        assert_eq!(self.hg.state.tick_counter - before, u64::from(n), "a tick a frame");
    }

    /// One press of `button` on player `seat`'s pad.
    fn tap(&mut self, seat: usize, button: Button) {
        pin_town(&mut self.hg.state.world, self.key);
        self.hg.state.gamepad.button_for_test(seat, button, true);
        self.hg.tickless_frames(1);
        self.hg.state.gamepad.button_for_test(seat, button, false);
        self.hg.tickless_frames(2);
    }

    /// The left trigger of player `seat`'s pad: Use, held or let go.
    fn hold(&mut self, seat: usize, held: bool) {
        self.hg.state.gamepad.trigger_for_test(seat, LeftTrigger2, if held { 1.0 } else { 0.0 });
    }

    /// One Use by player `seat`, looking at `at`.
    fn use_at(&mut self, seat: usize, at: Vec3) {
        self.step(10); // the last Use is over
        aim(&mut self.hg, seat, at);
        self.hold(seat, true);
        self.step(1);
        self.hold(seat, false);
        self.step(1);
    }

    /// Player `seat`'s part of the screen.
    fn area(&self, seat: usize) -> egui::Rect {
        let (v, ppp) = (self.hg.state.screens[seat].viewport, self.hg.state.renderer.egui.ctx.pixels_per_point());
        egui::Rect::from_min_size(egui::pos2(v.x as f32, v.y as f32) / ppp, egui::vec2(v.width as f32, v.height as f32) / ppp)
    }

    /// What player `seat` has in the gold frame.
    fn framed(&self, seat: usize) -> Vec<String> {
        framed_in(&self.hg, self.area(seat))
    }

    fn shows(&self, seat: usize, words: &str) -> bool {
        shown_all(&self.hg, words).iter().any(|at| self.area(seat).contains(at.center()))
    }

    /// Down the buttons of player `seat`'s window to `words`, with their own D-pad, and back up from the last when it is
    /// above: the frame keeps its place when the window's buttons change under it. The other player's window stays as it
    /// was.
    fn walk_to(&mut self, seat: usize, words: &str) {
        let other = self.framed(1 - seat);
        let mut seen: Vec<Vec<String>> = Vec::new();
        let mut way = DPadDown;
        while self.framed(seat) != [words.to_string()] {
            assert!(seen.len() < 40, "player {} never reached {words:?}: {seen:?}", seat + 1);
            self.tap(seat, way);
            seen.push(self.framed(seat));
            if seen.last() == Some(&vec!["Done".to_string()]) {
                way = DPadUp; // Done is the last of every window's buttons
            }
            assert_eq!(self.framed(1 - seat), other, "player {}'s D-pad is not the other's", seat + 1);
        }
    }

    /// Sneak and Use on the Cornerstone, as the guide has them open it.
    fn open_stone(&mut self, seat: usize) {
        self.tap(seat, RightThumb);
        self.step(2);
        self.use_at(seat, centre(self.stone));
        self.tap(seat, RightThumb);
        assert!(self.hg.state.players[seat].open_work_stone.is_some(), "player {}'s window is open", seat + 1);
    }

    fn held(&self, seat: usize, b: block::BlockId) -> u32 {
        self.hg.state.players[seat].inventory.slots_iter().flatten().filter(|s| s.item == Item::Block(b)).map(|s| u32::from(s.count)).sum()
    }

    fn row(&self) -> crate::works::state::SavedWork {
        work_row(&self.hg.state.world, self.stone)
    }

    /// Player one builds the stage the window offers as `label`, and the place puts it up.
    fn build(&mut self, label: &str) {
        self.open_stone(0);
        self.walk_to(0, label);
        self.tap(1, South);
        assert!(self.row().stage_anchor.is_none(), "player two's A starts nothing in player one's window");
        self.tap(0, South);
        let row = self.row();
        assert!(row.stage_anchor.is_some(), "{label}: {:?}", self.hg.state.players[0].open_work_stone.as_ref().and_then(|w| w.note));
        assert_eq!(row.stage_starter, Some(WorkKey::Home));
        assert!(self.shows(0, STOP_LABEL) || matches!(self.hg.state.work_stone_view(0), Some(StoneView::Chosen { build: Some(BuildOffer::UnderWay { may_stop: true, .. }), .. })));
        self.tap(0, East);
        assert!(self.hg.state.players[0].open_work_stone.is_none(), "B closes it");
        for _ in 0..8_000 {
            if self.row().stage_anchor.is_none() {
                // The next works beats settle the stage, and turn it to its next step.
                return self.step(60);
            }
            pin_town(&mut self.hg.state.world, self.key);
            self.hg.ticks(1);
        }
        panic!("{label}: still building");
    }
}

/// Presses on player one's pad in a menu, one after another.
fn pads(hg: &mut HeadlessGame, buttons: &[Button]) {
    for button in buttons {
        hg.state.gamepad.button_for_test(0, *button, true);
        hg.tickless_frames(1);
        hg.state.gamepad.button_for_test(0, *button, false);
        if !matches!(hg.state.mode, GameMode::Loading(_)) {
            hg.tickless_frames(2);
        }
    }
}

/// The game at Home, and a new world made there with player one's pad. Returns its folder's name.
pub(super) fn new_world_from_home() -> (HeadlessGame, String) {
    let mut hg = HeadlessGame { state: pollster::block_on(crate::GameState::new_headless(1280, 720)) };
    hg.state.gamepad = GamepadSystem::offline_for_test();
    hg.state.mode = GameMode::Menu(Box::new(MenuState::new()));
    hg.state.graphics.controls_card_seen = true;
    open_first_world(&mut hg);
    if let GameMode::Menu(m) = &mut hg.state.mode
        && let MenuDialog::Create { seed, .. } = &mut m.dialog
    {
        *seed = "42".into();
    }
    pads(&mut hg, &[South]);
    let name = load(&mut hg);
    assert_ne!(hg.state.world.pace, 0, "a world made at Home has a pace, so it can have a Town");
    hg.state.world.satoshi.enabled = false; // his house would look for this level ground
    (hg, name)
}

/// Player one's Save and Quit, back to Home.
pub(super) fn save_and_quit(hg: &mut HeadlessGame) {
    hg.state.reset_tick_timing();
    pads(hg, &[Start, DPadDown, DPadDown, South]);
    assert!(matches!(&hg.state.mode, GameMode::Menu(m) if m.worlds.len() == 1), "saved, and back at Home");
    hg.tickless_frames(5);
}

/// Open the one world Home lists, with player one's pad. Returns its folder's name.
pub(super) fn play_the_only_world(hg: &mut HeadlessGame) -> String {
    pads(hg, &[DPadDown, South]);
    load(hg)
}

/// Load what Home opened, and say who is in it.
fn load(hg: &mut HeadlessGame) -> String {
    assert!(matches!(hg.state.mode, GameMode::Loading(_)), "Home opened a world");
    let deadline = Instant::now() + Duration::from_secs(180);
    while !matches!(hg.state.mode, GameMode::Playing) {
        assert!(Instant::now() < deadline, "the world never loaded");
        hg.frames(1);
    }
    assert_eq!(hg.state.p1_gamepad, Some(0), "player one opened it with their pad");
    hg.state.world_name.clone()
}

/// The whole of Episode 4 up to the plaque, by two people on one sofa, the second new to the place and with nothing but a
/// controller. It is the full Aqueduct, both are on its plaque as people of their own, each thanks the other from the
/// window raising day opened, and it is all there when the world is opened again.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_two_players_on_one_sofa_raise_the_aqueduct_and_thank_each_other() {
    let _root = crate::save::WorldsRootGuard::new("sofa-great-work");
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, name) = new_world_from_home();

    // South of the stone, clear of the site, so both can stand at the middle arch.
    let (stone, key) = town_site(&mut hg, (0, 8));
    let stand = |x: f32| Vec3::new(stone.0 as f32 + x, stone.1 as f32, stone.2 as f32 + 4.5);
    hg.state.players[0].player.pos = stand(0.5);
    hg.state.players[0].player.velocity = Vec3::ZERO;
    hg.state.reset_tick_timing();
    let mut s = Sofa { hg, stone, key };
    s.step(5);

    // ── Player two drops in with A. Nobody has made them one of the place's people.
    assert_eq!(s.hg.state.players.len(), 1);
    s.tap(1, South);
    assert_eq!(s.hg.state.players.len(), 2, "A on a second controller seats player two");
    s.hg.state.players[1].player.pos = stand(1.7);
    s.step(5);

    // ── The Cornerstone, and both windows open at once.
    let bag = &mut s.hg.state.players[0].inventory;
    *bag = crate::inventory::Inventory::new();
    bag.set_slot(0, Some(ItemStack::new_block(block::WORK_STONE, 1)));
    for (at, (id, n)) in BRING.into_iter().enumerate() {
        bag.set_slot(9 + at, Some(ItemStack::new_block(id, n as u8)));
    }
    s.hg.state.players[0].hotbar_slot = 0;
    s.use_at(0, Vec3::new(stone.0 as f32 + 0.5, stone.1 as f32 - 0.02, stone.2 as f32 + 0.7));
    assert_eq!(s.hg.state.world.get_block(stone.0, stone.1, stone.2), block::WORK_STONE, "the left trigger places the Cornerstone");
    assert_eq!(s.held(0, block::WORK_STONE), 0);
    s.open_stone(0);
    s.open_stone(1);
    assert!(s.hg.state.players[0].open_work_stone.is_some(), "and player one's is still open");
    assert_eq!((s.framed(0), s.framed(1)), (Vec::new(), Vec::new()), "nothing is framed until a D-pad is used");
    let refusal = |s: &Sofa, seat: usize| match s.hg.state.work_stone_view(seat) {
        Some(StoneView::Choose { choices, .. }) => choices.iter().find(|c| c.id == def::AQUEDUCT).expect("listed").refusal.as_ref().map(|r| r.to_string()),
        other => panic!("the list of Works: {other:?}"),
    };
    assert_eq!(refusal(&s, 0), None, "player one may choose it here");
    assert_eq!(refusal(&s, 1).as_deref(), Some(SiteRefusal::NotMember.line()), "player two is new to the place");

    // ── Player one chooses it. Player two's pad does nothing to that, nor player one's B to player two's window.
    s.walk_to(1, "Choose The Aqueduct");
    s.tap(1, South);
    assert!(s.hg.state.world.works.is_empty(), "a newcomer's A chooses nothing");
    s.walk_to(0, "Choose The Aqueduct");
    s.tap(1, South);
    assert!(s.hg.state.world.works.is_empty(), "nor does it choose for player one");
    s.tap(0, South);
    assert_eq!(s.row().id, def::AQUEDUCT, "player one's A chose it");
    assert_eq!(s.row().deeds, [(DEED_CHOSE, 0, WorkKey::Home)]);
    s.tap(0, East);
    assert!(s.hg.state.players[0].open_work_stone.is_none() && s.hg.state.players[1].open_work_stone.is_some(), "B closes a player's own window");
    // Player two may look at what was chosen, and press Build: it takes one of the place's people.
    for _ in 0..2 {
        s.walk_to(1, "Build the footings"); // the first press only says the stone changed since they opened it
        s.tap(1, South);
    }
    assert_eq!(s.hg.state.players[1].open_work_stone.as_ref().and_then(|w| w.note), Some(StartRefusal::NotAMember.line()));
    assert!(s.row().stage_anchor.is_none());
    s.tap(1, East);
    assert!(s.hg.state.players[1].open_work_stone.is_none() && !s.hg.state.players[1].crafting_ui.open);

    // ── The footings and the arcade.
    s.build("Build the footings");
    s.build("Build the arcade");

    // ── A Keystone each, both from the middle arch, looking just above the sandstone on their own side.
    let sockets = [(stone.0 - 3, stone.1 + 2, stone.2 + 2), (stone.0 + 3, stone.1 + 2, stone.2 + 2)];
    let look = [
        Vec3::new(stone.0 as f32 - 3.0, stone.1 as f32 + 2.5, stone.2 as f32 + 2.5),
        Vec3::new(stone.0 as f32 + 4.0, stone.1 as f32 + 2.5, stone.2 as f32 + 2.5),
    ];
    let block_at = |s: &Sofa, c: Cell| s.hg.state.world.get_block(c.0, c.1, c.2);
    assert!(sockets.iter().all(|c| block_at(&s, *c) == block::AIR), "both sockets are open");
    s.hg.state.players[0].inventory.set_slot(0, Some(ItemStack::new_block(block::WORK_KEYSTONE, 2)));
    s.use_at(0, look[0]);
    assert_eq!(block_at(&s, sockets[0]), block::WORK_KEYSTONE, "player one sets the first: {:?}", s.hg.state.toast.as_ref().map(|t| &t.0));
    s.use_at(0, look[1]);
    assert_eq!((block_at(&s, sockets[1]), s.held(0, block::WORK_KEYSTONE)), (block::AIR, 1), "and not the second");
    assert_eq!(s.hg.state.toast.as_ref().map(|t| t.0.as_str()), Some(SOMEONE_ELSE));
    let second = s.hg.state.players[0].inventory.take_slot(0);
    s.hg.state.players[1].inventory.set_slot(0, second);
    s.hg.state.players[1].hotbar_slot = 0;
    s.use_at(1, look[1]);
    assert_eq!((block_at(&s, sockets[1]), s.held(1, block::WORK_KEYSTONE)), (block::WORK_KEYSTONE, 0), "player two sets it");
    assert_eq!(s.row().sockets, [(0, Setter::Person(WorkKey::Home)), (1, Setter::Person(WorkKey::Seat(1)))], "each as themselves");
    s.step(40);

    // ── The channel uses the last of what the guide says to bring, and no more.
    s.build("Build the channel");
    assert_eq!(BRING.map(|(id, _)| s.held(0, id)), [0, 0, 0], "64 sandstone, 60 glass and 35 Blue Wallpaper, all used");

    // ── The Raise: one player holding is not enough, two are.
    for seat in [0, 1] {
        aim(&mut s.hg, seat, centre(stone));
    }
    s.hold(0, true);
    s.step(80);
    let at = s.hg.state.world.works.at_stone(stone).unwrap();
    let holding = crate::works::raise::view(&s.hg.state.world, at, s.hg.state.tick_counter, &s.hg.state.works_seat_bodies()).expect("the Raise step");
    assert_eq!((holding.holding, holding.hands, holding.wait), (1, 2, None));
    assert!(s.row().under_way(), "one player holding raises nothing");
    s.hold(1, true);
    s.step(60);
    s.hold(0, false);
    s.hold(1, false);
    s.step(2);
    let row = s.row();
    assert!(!row.under_way(), "both holding raise it");
    assert_eq!(row.size, SIZE_FULL, "two people: the full Aqueduct");
    assert_eq!((row.hands_used_keystones, row.hands_used_raise), (0, 0), "with no villager's hand");
    let deeds = |kind: u8| row.deeds.iter().filter(|d| d.0 == kind).map(|d| d.2.clone()).collect::<Vec<_>>();
    assert_eq!(deeds(DEED_SET_KEYSTONE), [WorkKey::Home, WorkKey::Seat(1)], "both are named for their Keystone");
    assert_eq!((deeds(DEED_CHOSE), deeds(DEED_LAID).len()), (vec![WorkKey::Home], 3));
    assert_eq!(deeds(DEED_AT_RAISING), [WorkKey::Home], "the raising itself names the place's people");
    let lamp = (stone.0, stone.1 + 9, stone.2 + 2);
    let plaque_at = plaque::plaque_cell(&row).expect("a plaque");
    assert_eq!((block_at(&s, lamp), block_at(&s, plaque_at)), (block::LANTERN, block::WORK_PLAQUE), "the lamp and the plaque");

    // ── Raising day opens the plaque for both. Each thanks the other from that window, the second after the first has
    // changed the plaque under them.
    for seat in [0, 1] {
        assert!(s.hg.state.players[seat].open_work_plaque.as_ref().is_some_and(|w| w.raising_day), "player {}'s plaque opened", seat + 1);
    }
    for (seat, me, other) in [(0, WorkKey::Home, WorkKey::Seat(1)), (1, WorkKey::Seat(1), WorkKey::Home)] {
        s.walk_to(seat, "Give thanks");
        s.tap(1 - seat, South);
        assert_eq!(s.row().thanks.len(), seat, "only a player's own A gives their thanks");
        s.tap(seat, South);
        let thanks = s.row().thanks;
        assert_eq!(thanks.len(), seat + 1, "{:?}", s.hg.state.players[seat].open_work_plaque.as_ref().and_then(|w| w.note));
        assert!(matches!(&thanks[seat], Thanks { from, to, .. } if (from, to) == (&me, &other)), "{thanks:?}");
        assert_eq!(s.hg.state.players[seat].open_work_plaque.as_ref().and_then(|w| w.note), Some(THANKED_NOTE));
    }

    // ── Player one hangs the ribbon of player two's thanks, from the same window.
    s.walk_to(0, "Hang a ribbon");
    s.tap(0, South);
    assert!(s.hg.state.players[0].open_work_plaque.is_none());
    s.step(10);
    assert!(s.hg.state.players[0].armed_ribbon.is_some(), "the ribbon is still in hand after a while");
    s.use_at(0, Vec3::new(stone.0 as f32 - 0.5, stone.1 as f32 - 0.02, stone.2 as f32 + 3.5));
    assert_eq!(s.hg.state.toast.as_ref().map(|t| t.0.as_str()), Some(HUNG_TOAST));
    assert_eq!(s.row().ribbons.iter().map(|r| r.1.clone()).collect::<Vec<_>>(), [WorkKey::Seat(1)]);
    assert!(s.hg.state.players[1].open_work_plaque.is_some(), "player two is still reading");
    s.tap(1, East);
    assert!(s.hg.state.players[1].open_work_plaque.is_none());

    // ── Save and Quit, and the world opened again from Home.
    let before = s.row();
    save_and_quit(&mut s.hg);
    assert_eq!(play_the_only_world(&mut s.hg), name, "the same world");
    assert_eq!(s.hg.state.players.len(), 2, "and both are in it");
    assert_eq!(s.row(), before, "the Aqueduct, who raised it and their thanks are kept");
    for (c, b) in [(stone, block::WORK_STONE), (sockets[0], block::WORK_KEYSTONE), (sockets[1], block::WORK_KEYSTONE), (lamp, block::LANTERN), (plaque_at, block::WORK_PLAQUE)] {
        assert_eq!(block_at(&s, c), b, "{c:?}");
    }
    s.hg.state.reset_tick_timing();
    s.hg.state.world.satoshi.enabled = false;
    s.step(45);
    assert_eq!(s.row(), before, "and the works beats of a reopened world change nothing");

    // ── Each reads their thanks at the plaque, and has none left to give.
    s.hg.state.players[0].player.pos = stand(-1.5);
    s.hg.state.players[1].player.pos = stand(-0.5);
    s.step(3);
    for seat in [0, 1] {
        s.use_at(seat, centre(plaque_at));
        assert!(s.hg.state.players[seat].open_work_plaque.is_some(), "player {} opens it with the left trigger", seat + 1);
        s.hg.tickless_frames(3);
        assert!(s.shows(seat, "Someone left you thanks"));
        assert!(!s.shows(seat, "Give thanks"));
    }
}
