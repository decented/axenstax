//! Episode 5 of `docs/missions/latest.md`, "The room full of ideas", followed line by line through the real game: a Town
//! made at home with the guide's chest in it, its folder served by the guide's own command line, a signed-in player who
//! joins by typing the address the guide gives and is a newcomer there, and everything they do up to the Library standing
//! in the world at home again. The join is a real WebSocket to the server's own port, and every step after it is a Use, a
//! press on a drawn button, or a click in a window.
//!
//! Set by hand: the level site with a grown Town round it (`works_raise::town_site`), the blocks a newcomer would dig up,
//! where the player stands and looks, and the clock. The Town's numbers are pinned each tick, days are skipped, and a key
//! on this computer signs in place of the phone. The server's loop is the test's; `server_main`'s own tests run the
//! command line for real in another process.
use super::gate_crossing::{finish, sign_in_and_attest};
use super::great_works_raise::{aim, centre, pin_town, town_site, work_row};
use super::plaque_window::{click_point, click_words, look_at, painted, paper, shown_at};
use super::sofa_great_work::{new_world_from_home, play_the_only_world, save_and_quit};
use super::*;
use crate::authorship::AuthorKey;
use crate::block::{self, BlockId};
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::{Item, ItemStack};
use crate::menu::LobbyPage;
use crate::places::state::{Cell, PlaceKey};
use crate::plan::PlanData;
use crate::plan_wash::{design_hash, name_of};
use crate::server_main::{missions_command, TestBoot};
use crate::works::library_shelf::{self, Library, ShelfAt, LEAVE_MEANS, LESSER_DRAWINGS};
use crate::works::raise::SIZE_LESSER;
use crate::works::site::{check_always_on, SiteRefusal};
use crate::works::state::{SavedWork, WorkKey};
use crate::works::{def, plaque};
use crate::works_wire::WorkTarget;
use crate::worlds_ui::words;
use glam::Vec3;
use std::time::{Duration, Instant};

/// The guide's chest, in an order that leaves what is held in the hand on the hotbar.
fn chest() -> Vec<ItemStack> {
    let blocks = [
        (block::WORK_STONE, 1),
        (block::WORK_KEYSTONE, 2),
        (block::BLUEPRINT_PAPER, 16),
        (block::LANTERN, 2),
        (block::WALLPAPER_RED, 9),
        (block::WALLPAPER_GREEN, 8),
        (block::WALLPAPER_BLUE, 7),
        (block::GLASS, 64),
        (block::GLASS, 55),
    ];
    let stamp = ItemStack::new_tool(Tool::new(ToolType::DraftingStamp, ToolMaterial::Wood));
    std::iter::once(stamp).chain(blocks.into_iter().map(|(id, n)| ItemStack::new_block(id, n))).collect()
}

fn plans(hg: &HeadlessGame) -> Vec<PlanData> {
    hg.state.players[0]
        .inventory
        .slots_iter()
        .flatten()
        .filter_map(|s| match &s.item {
            Item::Plan(p) => Some((**p).clone()),
            _ => None,
        })
        .collect()
}

fn says(hg: &HeadlessGame, words: &str) -> bool {
    painted(hg).iter().any(|p| p.0 == words)
}

/// The player at the server, and the server.
struct Visit {
    hg: HeadlessGame,
    served: TestBoot,
    slot: usize,
    stone: Cell,
    key: PlaceKey,
}

impl Visit {
    /// `n` ticks of the server and of the game, a frame each; the Town stays a Town. The packets go over a real socket.
    fn step(&mut self, n: u32) {
        for _ in 0..n {
            pin_town(&mut self.served.hs.server.world, self.key);
            self.served.hs.tick();
            self.hg.state.play_timing.test_now = Some(self.hg.state.last_tick + Duration::from_millis(50));
            self.hg.frames(1);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        self.within(600, what, done);
    }

    fn within(&mut self, steps: u32, what: &str, done: impl Fn(&Self) -> bool) {
        for _ in 0..steps {
            if done(self) {
                return;
            }
            self.step(1);
        }
        panic!("{what}: toast {:?}, on screen {:?}", self.toast(), painted(&self.hg).iter().map(|p| &p.0).collect::<Vec<_>>());
    }

    /// On to the first beats of the next game day, when the place takes stock.
    fn next_day(&mut self) {
        let day = u64::from(crate::sim_clock::DAY_TICKS);
        let t = &mut self.served.hs.server.tick_counter;
        *t = (*t / day + 1) * day - 5;
        self.step(45);
    }

    fn toast(&self) -> Option<&str> {
        self.hg.state.toast.as_ref().map(|t| t.0.as_str())
    }

    fn at_server(&self, c: Cell) -> BlockId {
        self.served.hs.server.world.get_block(c.0, c.1, c.2)
    }

    /// The cell `(x, y, z)` from the Cornerstone's.
    fn cell(&self, x: i32, y: i32, z: i32) -> Cell {
        (self.stone.0 + x, self.stone.1 + y, self.stone.2 + z)
    }

    /// Stand on the level ground at `(x, z)` from the corner of the Cornerstone's cell.
    fn stand(&mut self, x: f32, z: f32) {
        let at = Vec3::new(self.stone.0 as f32 + x, self.stone.1 as f32, self.stone.2 as f32 + z);
        for p in [&mut self.hg.state.players[0].player, &mut self.served.hs.server.players[self.slot].player] {
            p.pos = at;
            p.velocity = Vec3::ZERO;
        }
        self.step(5);
        assert!((self.hg.state.players[0].player.pos - at).length() < 0.2, "standing where the test put them");
    }

    /// `item` in the hand, from the hotbar.
    fn take_in_hand(&mut self, item: &Item) {
        let at = (0..9).find(|i| self.hg.state.players[0].inventory.slot(*i).is_some_and(|s| s.item == *item));
        self.hg.state.players[0].hotbar_slot = at.unwrap_or_else(|| panic!("{item:?} is on the hotbar"));
        self.step(2);
    }

    /// One Use, looking at `at`.
    fn use_at(&mut self, at: Vec3) {
        self.step(10); // the last Use is over
        aim(&mut self.hg, 0, at);
        self.hg.state.input.cursor_captured = true;
        self.hg.state.input.right_held = true;
        self.step(1);
        self.hg.state.input.right_held = false;
        self.step(2);
    }

    /// Put `b` on top of the cell below `c`.
    fn place(&mut self, c: Cell, b: BlockId) {
        self.take_in_hand(&Item::Block(b));
        self.use_at(Vec3::new(c.0 as f32 + 0.5, c.1 as f32 - 0.02, c.2 as f32 + 0.5));
        self.until("placed", |v| v.at_server(c) == b);
    }

    /// Press the drawn button `words`, scrolling its window to it if it is out of sight: down to the end, then back up.
    fn press(&mut self, words: &str) {
        for turn in 0..240 {
            self.hg.tickless_frames(2);
            let at = shown_at(&self.hg, words);
            self.hg.tickless_frames(2);
            if at.is_some() && at == shown_at(&self.hg, words) {
                click_point(&mut self.hg, at.unwrap().center());
                return self.step(2);
            }
            if at.is_none() {
                let middle = self.hg.state.renderer.egui.ctx.content_rect().center();
                self.hg.state.renderer.egui.headless_events = vec![
                    egui::Event::PointerMoved(middle),
                    egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, if turn < 120 { -40.0 } else { 40.0 }), phase: egui::TouchPhase::Move, modifiers: Default::default() },
                ];
            }
            self.step(1);
        }
        panic!("{words:?} is never shown: {:?}", painted(&self.hg).iter().map(|p| &p.0).collect::<Vec<_>>());
    }

    fn held(&self, b: BlockId) -> u32 {
        held_units(&self.hg.state.players[0].inventory, &Item::Block(b))
    }

    fn row(&self) -> SavedWork {
        work_row(&self.served.hs.server.world, self.stone)
    }

    fn of_this_place(&self, who: &AuthorKey) -> bool {
        self.served.hs.server.world.places.places[&self.key].members.contains_key(who)
    }

    /// Sixteen blocks dug up on the way, in the last hotbar slot, and what was there in the bag.
    fn dig_up(&mut self, b: BlockId) {
        for inv in [&mut self.hg.state.players[0].inventory, &mut self.served.hs.server.players[self.slot].inventory] {
            if let Some(old) = inv.take_slot(8).filter(|s| s.item != Item::Block(block::COBBLESTONE)) {
                assert!(inv.slot(20).is_none());
                inv.set_slot(20, Some(old));
            }
            inv.set_slot(8, Some(ItemStack::new_block(b, 16)));
        }
        self.step(3);
    }

    /// A wall of sixteen: four by two on the ground at `x` and as many beside it, south of the site.
    fn build_sixteen(&mut self, x: i32, b: BlockId) {
        for x in [x, x + 4] {
            self.stand(x as f32 + 2.0, 8.0);
            for z in [11, 10] {
                for dx in 0..4 {
                    self.place(self.cell(x + dx, 0, z), b);
                }
            }
        }
    }

    /// Use on the Cornerstone, from inside the hall, and the window the server answers with.
    fn open_stone(&mut self) {
        self.stand(0.5, 3.0);
        self.use_at(centre(self.stone));
        let target = WorkTarget::Stone([self.stone.0, self.stone.1, self.stone.2]);
        assert_eq!(self.hg.state.players[0].open_joined_work, Some(target), "Use opens the Cornerstone's window");
        self.until("the window's body", |v| v.hg.state.remote_client.as_ref().is_some_and(|rc| rc.work_body().is_some()));
    }

    fn close(&mut self) {
        self.press("Done");
        assert!(self.hg.state.players[0].open_joined_work.is_none());
    }

    /// Press the stage's button and wait for the place to put it up.
    fn build(&mut self, label: &str) {
        self.open_stone();
        self.press(label);
        self.until(label, |v| v.row().stage_anchor.is_some());
        self.close();
        self.within(8_000, label, |v| v.row().stage_anchor.is_none());
        self.step(60); // the next works beats settle the stage
    }
}

/// Type `address` under Join a game as the guide says, and press Connect.
fn join(hg: &mut HeadlessGame, address: &str) {
    hg.frames(3);
    click_words(hg, words::PLAY_TOGETHER, 0);
    assert!(matches!(&hg.state.mode, GameMode::Menu(m) if m.page == LobbyPage::PlayTogether));
    hg.frames(2);
    assert!(says(hg, words::JOIN_A_GAME) && says(hg, words::ROOM_CODE));
    click_words(hg, crate::lan_ui::CODE_HINT, 0);
    hg.state.renderer.egui.headless_events = vec![egui::Event::Text(address.to_string())];
    hg.frames(2);
    assert!(matches!(&hg.state.mode, GameMode::Menu(m) if m.join_code == address), "typed");
    click_words(hg, words::CONNECT, 0);
}

/// The whole of Episode 5. One person at one computer: a lesser Library, the second Keystone and the second pair of hands
/// a villager's.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256), and signs the process in: run it with --test-threads=1"]
fn game_harness_the_room_full_of_ideas_from_home_to_a_server_and_home_again() {
    struct SignedOut;
    impl Drop for SignedOut {
        fn drop(&mut self) {
            finish();
            crate::game_loop::TEST_PHONE.set(None);
        }
    }
    let _root = crate::save::WorldsRootGuard::new("room-full-of-ideas");
    finish();
    let _signed_out = SignedOut;

    // ── At home, off camera: the Town, level ground for the site, the chest beside it, and Save and Quit.
    let (mut hg, name) = new_world_from_home();
    let (stone, key) = town_site(&mut hg, (11, 11));
    let library = def::work(def::LIBRARY).expect("the Library");
    assert_eq!(check_always_on(&hg.state.world, library), Err(SiteRefusal::NeedsAlwaysOn), "not at home");
    assert!(SiteRefusal::NeedsAlwaysOn.line().starts_with("A Library stands in a world that stays on"));
    let chest_at = (stone.0 + 9, stone.1, stone.2 + 11);
    hg.state.world.set_block(chest_at.0, chest_at.1, chest_at.2, block::CHEST);
    let mut data = crate::chest::ChestData::new();
    for (slot, stack) in data.slots.iter_mut().zip(chest()) {
        *slot = Some(stack);
    }
    hg.state.world.insert_chest(chest_at, data);
    save_and_quit(&mut hg);

    // ── The server, from the guide's line. Its own port is the guide's 6767; a port of the test's own is added.
    let mut args = missions_command(&name);
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    args.extend(["--port".to_string(), port.to_string()]);
    let mut served = TestBoot::start(&args).expect("the guide's line starts the server on the Town's world");
    served.hs.server.difficulty = crate::survival::Difficulty::Peaceful; // nothing comes for a player who stands still
    let up = Instant::now() + Duration::from_secs(20);
    while std::net::TcpStream::connect(("localhost", port)).is_err() {
        assert!(Instant::now() < up, "the server never listened");
        std::thread::sleep(Duration::from_millis(20));
    }

    // ── Sign in, and join by the address.
    let phone = nostr::Keys::generate();
    sign_in_and_attest(&phone);
    crate::game_loop::TEST_PHONE.set(Some(phone.clone()));
    let npub = crate::hosted_server::verified_npub(Some(phone.public_key().to_bytes())).expect("an npub");
    let me = AuthorKey::Npub(npub.clone());
    join(&mut hg, &format!("ws://localhost:{port}"));
    let deadline = Instant::now() + Duration::from_secs(180);
    while !matches!(hg.state.mode, GameMode::Playing) || served.hs.server.players.is_empty() {
        let notice = if let GameMode::Menu(m) = &hg.state.mode { m.notice.clone() } else { None };
        assert!(notice.is_none() && Instant::now() < deadline, "never joined: {notice:?}");
        served.hs.tick();
        hg.frames(1);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(hg.state.joined());
    let slot = served.hs.server.players.iter().position(|p| p.verified_pubkey == Some(phone.public_key().to_bytes())).expect("joined as themselves");
    hg.state.reset_tick_timing();
    let mut v = Visit { hg, served, slot, stone, key };
    v.step(40);
    assert!(v.hg.state.players[0].inventory.slots_iter().flatten().next().is_none(), "a bag doesn't travel to the server");

    // ── The chest came with the world, and a newcomer may empty it.
    v.stand(7.0, 10.5);
    v.use_at(centre(chest_at));
    v.until("the chest opens", |v| v.hg.state.players[0].shared_container.is_some());
    v.press("Take all");
    v.until("all of it", |v| v.held(block::GLASS) == 119 && v.served.hs.server.players[v.slot].inventory.slots_iter().flatten().count() == 10);
    v.press("Close");
    assert!(v.hg.state.players[0].open_chest.is_none());

    // ── A newcomer can put the Cornerstone in the middle of the floor, and can't choose yet.
    v.stand(0.5, 3.0);
    v.place(stone, block::WORK_STONE);
    v.open_stone();
    v.until("who may choose", |v| says(&v.hg, SiteRefusal::NotMember.line()));
    assert!(SiteRefusal::NotMember.line().starts_with("Only people of this place can choose a Great Work."));
    v.close();

    // ── Sixteen of what a Town gives away count for nothing; sixteen of their own do, when the next day begins.
    v.dig_up(block::COBBLESTONE);
    v.build_sixteen(-11, block::COBBLESTONE);
    assert_eq!(v.held(block::COBBLESTONE), 16, "stone costs nothing here");
    v.next_day();
    assert!(!v.of_this_place(&me), "and earns nothing");
    v.dig_up(block::DIRT);
    v.build_sixteen(-3, block::DIRT);
    assert_eq!(v.held(block::DIRT), 0, "dirt is used up");
    v.step(60);
    assert!(!v.of_this_place(&me), "not before the day is out");
    v.next_day();
    v.until("the game says so", |v| v.toast() == Some("You are of this place now."));
    assert!(v.of_this_place(&me));

    // ── Choose the Library and build the reading room.
    v.open_stone();
    v.press("Choose The Library");
    v.until("chosen", |v| v.served.hs.server.world.works.at_stone(v.stone).is_some());
    assert_eq!(v.row().id, def::LIBRARY);
    v.close();
    v.build("Build the reading room");

    // ── From outside, a Keystone at eye level beside the door in the south wall. The other waits until a villager's hand is ready.
    let sockets = [v.cell(3, 1, 5), v.cell(-3, 1, 5)];
    assert_eq!(sockets.map(|c| v.at_server(c)), [block::AIR; 2]);
    for y in 0..3 {
        assert_eq!(v.at_server(v.cell(0, y, 5)), block::AIR, "the door faces south");
    }
    v.take_in_hand(&Item::Block(block::WORK_KEYSTONE));
    v.stand(3.5, 7.8);
    let eye = v.hg.state.players[0].player.eye_pos();
    v.use_at(Vec3::new(sockets[0].0 as f32 + 0.5, eye.y, sockets[0].2 as f32));
    v.until("the Keystone", |v| v.at_server(sockets[0]) == block::WORK_KEYSTONE);
    v.step(60);
    assert_eq!(v.at_server(sockets[1]), block::AIR, "nobody has come yet");
    v.next_day();
    v.until("a villager's hand is ready", |v| v.row().hands_ready == 1);
    // The hand is help, not a builder: the same player sets the second Keystone with it.
    v.stand(-2.5, 7.8);
    let eye = v.hg.state.players[0].player.eye_pos();
    v.use_at(Vec3::new(sockets[1].0 as f32 + 0.5, eye.y, sockets[1].2 as f32));
    v.until("the second Keystone", |v| v.at_server(sockets[1]) == block::WORK_KEYSTONE);
    v.step(60);

    // ── The roof and the lantern, with the last of the chest's glass, wallpaper and lanterns.
    v.build("Build the roof");
    v.build("Build the lantern");
    for b in [block::GLASS, block::WALLPAPER_RED, block::WALLPAPER_GREEN, block::WALLPAPER_BLUE, block::LANTERN, block::WORK_STONE] {
        assert_eq!(v.held(b), 0, "block {b}: the chest held just enough");
    }

    // ── Hold Use on the Cornerstone. Alone, the second pair of hands is a villager's, with a new day.
    v.stand(0.5, 3.0);
    aim(&mut v.hg, 0, centre(stone));
    let hold = |v: &mut Visit, held: bool| {
        v.hg.state.input.cursor_captured = true;
        v.hg.state.input.right_held = held;
    };
    hold(&mut v, true);
    v.step(80);
    hold(&mut v, false);
    v.step(5);
    assert!(v.row().under_way(), "one pair of hands raises nothing");
    v.next_day();
    aim(&mut v.hg, 0, centre(stone));
    hold(&mut v, true);
    v.until("raised", |v| !v.row().under_way());
    hold(&mut v, false);
    let row = v.row();
    assert_eq!(row.size, SIZE_LESSER, "one person: a lesser Library");
    assert!(row.deeds.iter().any(|d| d.2 == WorkKey::Npub(npub.clone())));
    let plaque_at = plaque::plaque_cell(&row).expect("a plaque");
    assert_eq!(plaque_at, v.cell(0, 1, -3), "on the lectern");
    let target = WorkTarget::Plaque([plaque_at.0, plaque_at.1, plaque_at.2]);
    v.until("raising day opens the plaque", |v| v.hg.state.players[0].open_joined_work == Some(target));
    v.close();
    let shelf = Library { at: ShelfAt { place: row.place, incarnation: row.incarnation }, standing: true, alive: true, capacity: LESSER_DRAWINGS };
    let shelved = |w: &crate::world::World| library_shelf::list(w, &shelf, None).expect("the shelf").into_iter().map(|d| d.design).collect::<Vec<_>>();
    assert_eq!(LESSER_DRAWINGS, 16);
    assert!(shelved(&v.served.hs.server.world).is_empty(), "nothing gets on the shelf by itself");

    // ── Something small, drawn: four sheets that touch, a build of three on top, the Drafting Stamp, and Confirm.
    v.dig_up(block::COBBLESTONE);
    v.stand(1.0, -8.0);
    v.take_in_hand(&Item::Block(block::BLUEPRINT_PAPER));
    for (x, z) in [(0, -11), (1, -11), (0, -10), (1, -10)] {
        let floor = v.cell(x, -1, z);
        v.use_at(Vec3::new(floor.0 as f32 + 0.5, floor.1 as f32 + 0.98, floor.2 as f32 + 0.5));
        let top = crate::mesh::Face::Top.index();
        v.until("the sheet lies flat", |v| v.hg.state.world.face_attachment_at(floor, top).is_some());
    }
    for c in [v.cell(0, 0, -11), v.cell(1, 0, -11), v.cell(0, 1, -11)] {
        v.place(c, block::COBBLESTONE);
    }
    v.until("it is all in sight", |v| v.hg.state.world.get_block(v.stone.0, v.stone.1 + 1, v.stone.2 - 11) == block::COBBLESTONE);
    v.take_in_hand(&chest()[0].item);
    v.use_at(centre(v.cell(1, 0, -11)));
    assert!(v.hg.state.players[0].pending_capture.is_some(), "{:?}", v.toast());
    v.press("Confirm");
    let drawing = plans(&v.hg).pop().expect("the drawing is in the bag");
    let design = design_hash(&drawing);
    assert_eq!(drawing.cells.len(), 3);
    assert!(drawing.is_master && !drawing.develop_state.is_developed(), "their own, and faint");
    v.until("the server knows whose it is", |v| v.served.hs.server.world.plan_tables.makers.contains_key(&design));

    // ── Leave it: the plaque on the lectern, Look at the drawings, what leaving means, and Leave it here.
    let papers = v.held(block::BLUEPRINT_PAPER);
    assert_eq!(papers, 12);
    v.stand(0.5, -0.6);
    v.use_at(centre(plaque_at));
    assert_eq!(v.hg.state.players[0].open_joined_work, Some(target), "Use on the plaque opens it");
    v.press("Look at the drawings");
    v.until("their drawing is listed", |v| says(&v.hg, "Leave it here"));
    assert_eq!(LEAVE_MEANS, "Anyone who comes here can copy this, build it and change it.");
    assert!(says(&v.hg, LEAVE_MEANS));
    assert!(shelved(&v.served.hs.server.world).is_empty());
    v.press("Leave it here");
    v.until("it says so", |v| says(&v.hg, "Your drawing is on the shelf."));
    assert_eq!(shelved(&v.served.hs.server.world), [design]);
    v.until("and may be taken down", |v| says(&v.hg, "Take it down"));
    assert!(says(&v.hg, &name_of(&design)), "by its two-word name");

    // ── Take a copy: it costs nothing, and it is blue at once.
    v.press("Take a copy");
    v.until("the copy is in the bag", |v| plans(&v.hg).len() == 2);
    assert_eq!(v.held(block::BLUEPRINT_PAPER), papers, "a lively Town's copies are free");
    let copy = plans(&v.hg).into_iter().find(|p| !p.is_master).expect("a copy");
    assert!(design_hash(&copy) == design && copy.develop_state.is_developed());
    v.close();

    // ── A faint one can't be laid out here to turn blue.
    v.take_in_hand(&Item::Plan(Box::new(drawing)));
    v.stand(0.5, 3.0);
    v.use_at(Vec3::new(stone.0 as f32 + 2.5, stone.1 as f32 - 0.02, stone.2 as f32 + 2.5));
    assert_eq!(v.toast(), Some("Lay Plans flat in your own worlds."));

    // ── Ctrl+C in the server's window, and the game comes back to its first screen.
    let Visit { mut hg, served, .. } = v;
    served.stop().expect("it saves and closes");
    let deadline = Instant::now() + Duration::from_secs(60);
    while !matches!(hg.state.mode, GameMode::Menu(_)) {
        assert!(Instant::now() < deadline, "still in the server's world");
        hg.frames(1);
        std::thread::sleep(Duration::from_millis(5));
    }

    // ── The world opens at home again, with the Library standing and the drawing on its shelf.
    if let GameMode::Menu(m) = &mut hg.state.mode {
        m.notice = None;
        m.page = LobbyPage::Home;
    }
    hg.tickless_frames(5);
    assert_eq!(play_the_only_world(&mut hg), name);
    assert!(!hg.state.joined());
    hg.state.world.satoshi.enabled = false;
    assert_eq!(work_row(&hg.state.world, stone), row);
    let at_home = |c: Cell| hg.state.world.get_block(c.0, c.1, c.2);
    assert_eq!((at_home(stone), at_home(plaque_at)), (block::WORK_STONE, block::WORK_PLAQUE));
    assert_eq!(sockets.map(at_home), [block::WORK_KEYSTONE; 2]);
    assert_eq!(shelved(&hg.state.world), [design]);

    // ── It is in their folio too: a Drafting Table in a world of their own draws it for one Blueprint Paper.
    let table = (stone.0 + 5, stone.1, stone.2 - 10);
    hg.state.world.set_block(table.0, table.1, table.2, block::DRAFTING_TABLE);
    let p = &mut hg.state.players[0];
    p.player.pos = Vec3::new(table.0 as f32 + 0.5, table.1 as f32, table.2 as f32 + 2.5);
    p.player.velocity = Vec3::ZERO;
    p.inventory = crate::inventory::Inventory::new();
    p.inventory.set_slot(20, Some(paper(1)));
    hg.tickless_frames(2);
    look_at(&mut hg, 0, table);
    right_click(&mut hg);
    hg.frames(4);
    assert!(says(&hg, "Draw from your folio"), "{:?}", painted(&hg).iter().map(|p| &p.0).collect::<Vec<_>>());
    assert!(says(&hg, &name_of(&design)));
    click_words(&mut hg, crate::drafting_ui::DRAW, 0);
    assert_eq!(held_units(&hg.state.players[0].inventory, &Item::Block(block::BLUEPRINT_PAPER)), 0, "for one paper");
    let drawn = plans(&hg);
    assert_eq!(drawn.len(), 1);
    assert!(design_hash(&drawn[0]) == design && drawn[0].develop_state.is_developed(), "ready to build");
}
