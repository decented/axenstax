//! Tier 3 S5 (T §4.7) — a Site Board's ask rows: the asks and closed-ask ticks of the Place standing at
//! the BOARD's column, read by `site_board_client::board_rows` (the function the game's draw call reads
//! them with) and drawn by the real window (`site_board_ui::draw_site_board_ui_measured` on a bare egui
//! context). A joined client's rows come from the Place views it actually received (a real
//! `HostedServer` and a real `RemoteClient`, `push_joiner::Joiner`); a local seat's from its world's
//! table. The clicks, the smallest seat and the Strict seat through a real `GameState` are the
//! `HeadlessGame` tests in `test_game_harness/tests/places.rs`.

use super::places::{break_hearth, place_hearth, FOUNDER};
use super::places_joined::{cell_beside, founded_by_the_host, rig};
use super::push_joiner::Joiner;
use crate::authorship::AuthorKey;
use crate::block;
use crate::hosted_server::HostedServer;
use crate::places::state::{Place, PlaceKey, PlaceKind};
use crate::places_wire::{view_of, BEAT_TICKS};
use crate::play_mode::PlayMode;
use crate::site_board::SiteBoard;
use crate::site_board_client::board_rows;
use crate::world::World;

type Cell = (i32, i32, i32);

/// What the real window draws for the board at `cell` with these rows: each ask row's words and tick.
pub(crate) fn drawn(asks: [u8; 3], closed: u16, board: &SiteBoard, read_only: bool) -> crate::site_board_ui::DrawnBoard {
    let ctx = egui::Context::default();
    let seat = crate::screen::ViewportRect::full(1280, 720);
    let mut out = None;
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            out = Some(crate::site_board_ui::draw_site_board_ui_measured(ctx, &seat, 0, board, asks, closed, &[], read_only, None));
        });
    }
    out.expect("drawn")
}

/// The rows a seat's board at `cell` draws: `remote` is a joined client's Place views, `None` a local seat.
pub(crate) fn drawn_rows(world: &World, remote: Option<&crate::places_client::RemotePlaces<crate::places_wire::PlaceView>>, cell: Cell) -> Vec<(&'static str, bool)> {
    let (asks, closed) = board_rows(world, remote, cell);
    drawn(asks, closed, &SiteBoard::default(), false).asks.into_iter().map(|r| (r.words, r.ticked)).collect()
}

fn joined_rows(j: &Joiner, cell: Cell) -> Vec<(&'static str, bool)> {
    drawn_rows(&j.world, Some(j.rc.remote_places()), cell)
}

fn local_rows(world: &World, cell: Cell) -> Vec<(&'static str, bool)> {
    drawn_rows(world, None, cell)
}

/// The rows the Place itself would show, worded as the window words them.
fn rows_of(place: &Place) -> Vec<(&'static str, bool)> {
    crate::site_board_ui::ask_rows(place.asks, place.closed_asks)
}

fn run(hs: &mut HostedServer, j: &mut Joiner, n: u32) {
    for _ in 0..n {
        j.ack();
        hs.tick();
        j.take_in();
    }
}

fn place(hs: &HostedServer, key: PlaceKey) -> &Place {
    &hs.server.world.places.places[&key]
}

fn run_until(hs: &mut HostedServer, j: &mut Joiner, cap: u32, what: &str, done: impl Fn(&HostedServer) -> bool) {
    for _ in 0..cap {
        if done(hs) {
            return;
        }
        run(hs, j, 1);
    }
    assert!(done(hs), "{what}: not within {cap} ticks");
}

fn to_recount(hs: &mut HostedServer, j: &mut Joiner, key: PlaceKey) {
    let before = place(hs, key).counted_tick;
    run(hs, j, 1);
    run_until(hs, j, 1_400, "a recount", |hs| place(hs, key).counted_tick != before);
}

/// The joiner holds the server's view of the Place at `key` (two beats after any change).
fn told(hs: &mut HostedServer, j: &mut Joiner, key: PlaceKey) {
    run(hs, j, 2 * BEAT_TICKS as u32);
    let want = view_of(place(hs, key), false);
    assert_eq!(j.rc.remote_places().view(key).map(|(_, v)| *v), Some(want), "the joiner holds the Place as it stands");
}

fn key_of(cell: Cell) -> PlaceKey {
    PlaceKey::new(cell.0.div_euclid(16), cell.2.div_euclid(16))
}

/// A Place founded by the host beside the joiner, recounted, with asks to show, and told to the joiner.
fn asking_place(tag: &str) -> (crate::save::WorldsRootGuard, HostedServer, Joiner, Cell, PlaceKey) {
    let (g, mut hs, mut j, slot) = rig(tag, false);
    let hearth = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, hearth);
    run_until(&mut hs, &mut j, 3_000, "a recount with asks", |hs| {
        let p = place(hs, key);
        p.counted_tick.is_some() && p.asks != [0; 3]
    });
    told(&mut hs, &mut j, key);
    (g, hs, j, hearth, key)
}

/// A quiet Place showing Life asks (ask 2 among them), then a Commons Stone in it and the recount after:
/// ask 2 is ticked and other asks are current. The seed's land would make the Place alive once its
/// scan knows Life, so Life is set low by hand then (as the Place-view tests do).
fn ticked_place(tag: &str) -> (crate::save::WorldsRootGuard, HostedServer, Joiner, Cell, PlaceKey) {
    let (g, mut hs, mut j, slot) = rig(tag, false);
    let hearth = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, hearth);
    run_until(&mut hs, &mut j, 3_000, "Life known", |hs| place(hs, key).life_known);
    {
        let p = hs.server.world.places.places.get_mut(&key).unwrap();
        p.life = 0;
        p.life_rem = 0;
    }
    to_recount(&mut hs, &mut j, key);
    assert!(place(&hs, key).asks.contains(&2), "a quiet Place asks for open ground: {:?}", place(&hs, key).asks);
    hs.server.world.place_player_block(hearth.0 + 2, hearth.1, hearth.2, block::COMMONS_STONE);
    to_recount(&mut hs, &mut j, key);
    let p = place(&hs, key);
    assert_eq!(p.closed_asks & (1 << 2), 1 << 2, "ask 2 closed at the recount");
    assert!(p.asks.iter().any(|&a| a != 0), "and other asks are current: {:?}", p.asks);
    told(&mut hs, &mut j, key);
    (g, hs, j, hearth, key)
}

/// A village Place with no Hearth (the kind worldgen founds) shows its asks on a board in it to a joiner:
/// the rows the joined client draws are the asks of the view it received, and the server's.
#[test]
fn a_board_in_a_hearthless_village_shows_its_places_asks_to_a_joiner() {
    let (_g, mut hs, mut j, slot) = rig("board-village", false);
    let board = cell_beside(&hs, slot, 2, 0, 1);
    hs.server.world.place_player_block(board.0, board.1, board.2, block::SITE_BOARD);
    let key = key_of(board);
    hs.server.world.places.places.insert(key, Place::new(key, PlaceKind::Village, 1));
    run_until(&mut hs, &mut j, 3_000, "the village recounted with asks", |hs| {
        let p = place(hs, key);
        p.counted_tick.is_some() && p.asks != [0; 3]
    });
    told(&mut hs, &mut j, key);
    let p = place(&hs, key).clone();
    assert_eq!((p.kind, p.hearth), (PlaceKind::Village, None), "a village with no Hearth");
    let rows = joined_rows(&j, board);
    assert!(!rows.is_empty(), "the joiner's board shows rows");
    assert_eq!(rows, rows_of(&p), "the rows are the Place's asks, worded as the Hearth words them");
    let view = j.rc.remote_places().view(key).map(|(_, v)| *v).expect("received");
    assert_eq!(rows, crate::site_board_ui::ask_rows(view.asks, view.closed_asks), "drawn from the view it received");
    assert_eq!(local_rows(&hs.server.world, board), rows, "and a local seat's board on the authority's world draws the same");
}

/// Two boards in different chunk columns of one Place draw the same rows, joined and local; a board
/// outside the footprint draws none.
#[test]
fn two_boards_in_one_place_show_the_same_rows() {
    let (_g, mut hs, mut j, hearth, key) = asking_place("board-two");
    let first = (hearth.0 - 1, hearth.1, hearth.2 + 1);
    let second = (hearth.0 + 32, hearth.1, hearth.2 - 20);
    assert_ne!(key_of(first), key_of(second), "two chunk columns");
    let outside = (hearth.0 + 16 * 6, hearth.1, hearth.2);
    for cell in [first, second] {
        hs.server.world.place_player_block(cell.0, cell.1, cell.2, block::SITE_BOARD);
    }
    run(&mut hs, &mut j, 2);
    let p = place(&hs, key).clone();
    assert!(p.key.contains_column(second.0.div_euclid(16), second.2.div_euclid(16)), "the second board is in the Place");
    assert!(!p.key.contains_column(outside.0.div_euclid(16), outside.2.div_euclid(16)), "the third is not");
    let want = rows_of(&p);
    assert!(!want.is_empty());
    for (who, rows) in [
        ("joined, first", joined_rows(&j, first)),
        ("joined, second", joined_rows(&j, second)),
        ("local, first", local_rows(&hs.server.world, first)),
        ("local, second", local_rows(&hs.server.world, second)),
    ] {
        assert_eq!(rows, want, "{who}");
    }
    assert!(joined_rows(&j, outside).is_empty() && local_rows(&hs.server.world, outside).is_empty(), "outside the Place: no rows");
}

/// Between recounts, with a current ask and a closed tick showing, the world is switched to Creative: the
/// Place is frozen and the board keeps both, for a local seat and a joined seat; the Hearth window's body
/// shows the same current asks.
#[test]
fn a_board_keeps_its_asks_and_ticks_when_the_world_is_switched_to_creative() {
    let (_g, mut hs, mut j, hearth, key) = ticked_place("board-creative");
    let board = (hearth.0 - 1, hearth.1, hearth.2 + 1);
    hs.server.world.place_player_block(board.0, board.1, board.2, block::SITE_BOARD);
    let before = place(&hs, key).clone();
    let rows = rows_of(&before);
    assert!(rows.iter().any(|r| r.1) && rows.iter().any(|r| !r.1), "a current ask and a tick: {rows:?}");
    hs.server.set_play_mode(PlayMode::Creative);
    run(&mut hs, &mut j, 1_400);
    assert!(hs.server.world.places.creative, "the Places are frozen");
    let now = place(&hs, key).clone();
    assert_eq!((now.counted_tick, now.asks, now.closed_asks), (before.counted_tick, before.asks, before.closed_asks), "no recount while frozen");
    assert_eq!(joined_rows(&j, board), rows, "the joined seat's board keeps its asks and its tick");
    assert_eq!(local_rows(&hs.server.world, board), rows, "and the local seat's");
    // The Hearth window's body, built by the one function both seats' windows are built with.
    let inputs = crate::places::standing::ViewInputs { viewer: Some(&FOUNDER), current_name: &|_| None, guests: Vec::new(), irrigated: false, standing_on: false };
    let body = crate::places::standing::view_body(&now, &inputs);
    assert_eq!(body.asks, now.asks, "the Hearth window shows the same current asks");
    let current: Vec<_> = body.asks.iter().filter_map(|&a| crate::hearth_ui::ask_words(a)).collect();
    assert_eq!(current, rows.iter().filter(|r| !r.1).map(|r| r.0).collect::<Vec<_>>(), "as the board's unticked rows");
}

/// A Place's asks are saved; in a world reopened with no pace, the standing Place still shows them on a
/// board (local, through a real save and reopen); a joined board in a world whose pace is set to 0 keeps
/// showing what it was told.
#[test]
fn a_board_in_a_pace_zero_world_shows_a_standing_places_saved_ask() {
    let _root = crate::save::WorldsRootGuard::new("board-pace-zero");
    let name = "board-pace-zero";
    let mut h = crate::test_harness::TestHost::start_with(crate::test_harness::TestConfig { world_name: name.into(), ..Default::default() });
    h.server.world.pace = 2;
    let hearth = (40, 64, 40);
    let board = (38, 64, 41);
    for x in 34..=46 {
        for z in 34..=46 {
            h.server.world.set_block(x, 63, z, block::STONE);
            for y in 64..68 {
                h.server.world.set_block(x, y, z, block::AIR);
            }
        }
    }
    h.teleport_player(0, glam::Vec3::new(40.5, 64.0, 42.5));
    place_hearth(&mut h.server.world, hearth, &FOUNDER).expect("a Place");
    h.server.world.place_player_block(board.0, board.1, board.2, block::SITE_BOARD);
    let key = key_of(hearth);
    for _ in 0..3_000 {
        let p = &h.server.world.places.places[&key];
        if p.counted_tick.is_some() && p.asks != [0; 3] {
            break;
        }
        h.server.ecs.clear();
        h.tick(1);
    }
    let asks = h.server.world.places.places[&key].asks;
    assert_ne!(asks, [0; 3], "a recount set asks");
    h.server.try_save().expect("saved");
    drop(h);
    let mut back = crate::server::GameServer::new(0, name.into(), 42);
    back.initial_load().expect("reopens");
    back.world.pace = 0;
    let p = back.world.places.places.get(&key).expect("the Place stands after the reopen");
    assert_eq!((p.asks, p.closed_asks), (asks, 0), "its saved asks, without ticks");
    let rows = local_rows(&back.world, board);
    assert!(!rows.is_empty() && rows == crate::site_board_ui::ask_rows(asks, 0), "the board shows the saved asks at pace 0: {rows:?}");

    let (_g, mut hs, mut j, hearth, key) = asking_place("board-pace-zero-joined");
    let board = (hearth.0 - 1, hearth.1, hearth.2 + 1);
    let want = rows_of(place(&hs, key));
    hs.server.world.pace = 0;
    j.world.pace = 0;
    run(&mut hs, &mut j, 1_400);
    assert_eq!(joined_rows(&j, board), want, "joined: the rows stay at pace 0");
    assert_eq!(local_rows(&hs.server.world, board), want, "and a local seat's on the authority's world");
}

/// While a Place is Removed (its Hearth broken, before it is put back) a board in its footprint shows no
/// rows, local or joined, and the empty line shows on a board with no jobs.
#[test]
fn a_board_shows_no_rows_while_its_place_is_removed() {
    let (_g, mut hs, mut j, hearth, key) = asking_place("board-removed");
    let board = (hearth.0 - 1, hearth.1, hearth.2 + 1);
    assert!(!joined_rows(&j, board).is_empty() && !local_rows(&hs.server.world, board).is_empty(), "rows while it stands");
    break_hearth(&mut hs.server.world, hearth, Some(&AuthorKey::Local(0)), false).expect("the founder breaks it");
    run(&mut hs, &mut j, 2 * BEAT_TICKS as u32);
    assert!(place(&hs, key).removed(), "the Place is Removed and keeps its footprint");
    assert!(place(&hs, key).asks != [0; 3] || place(&hs, key).closed_asks != 0, "with its asks still stored");
    assert!(j.rc.remote_places().view(key).is_none(), "the joiner was told it is gone");
    assert!(joined_rows(&j, board).is_empty(), "joined: no rows");
    assert!(local_rows(&hs.server.world, board).is_empty(), "local: no rows");
    let (asks, closed) = board_rows(&hs.server.world, None, board);
    assert!(drawn(asks, closed, &SiteBoard::default(), false).lines.contains(&crate::site_board_ui::EMPTY_LINE), "the empty line instead");
}
