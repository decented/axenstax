//! The Trials look inventory: every visual piece of the Trials section, shot to
//! PNGs for an art review (this only takes the pictures; the contact sheets and
//! `INDEX.md` are made from them by `tools/trials-look/make_sheets.py`).
//!
//! Run (one build, one test; the GPU is needed):
//!   lane-cargo.sh trials-look test --lib -- --ignored --test-threads=1 --nocapture game_harness_trials_look_inventory
//! Output: the directory in `TRIALS_LOOK_OUT` (default: a `trials-look-inventory` folder in the
//! temp dir).
//! `TRIALS_LOOK_PARTS=gallery,cards,album,trial,island,start,blocks,sheets` runs only those
//! parts (default: all). Fixed fixtures throughout: the "several" unlock state, the
//! fixture postcards, "Show every trial" on, fixed seeds (each trial's own).
use super::torch_diag::{pose_eye, set_time, settle};
use super::*;
use crate::graphics_settings::{GraphicsPreset, GraphicsSettings};
use crate::renderer::Renderer;
use crate::trials::{TrialRef, TRIAL_ORDER};
use glam::Vec3;

const DESKTOP: (u32, u32) = (1280, 800);
const TABLET: (u32, u32) = (834, 1112);
const PHONE: (u32, u32) = (390, 844);
/// A page tall enough to hold every shelf, so one picture shows them all.
const TALL: u32 = 1700;

fn out_dir() -> String {
    std::env::var("TRIALS_LOOK_OUT")
        .unwrap_or_else(|_| std::env::temp_dir().join("trials-look-inventory").display().to_string())
}

fn want(part: &str) -> bool {
    std::env::var("TRIALS_LOOK_PARTS").map_or(true, |v| v.split(',').any(|p| p.trim() == part))
}

fn sub(out: &str, name: &str) -> String {
    let d = format!("{out}/{name}");
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn tokens() -> Vec<&'static str> {
    TRIAL_ORDER
        .iter()
        .map(|(_, r)| match r {
            TrialRef::Race(t) | TrialRef::Challenge(t) => *t,
        })
        .collect()
}

fn fixture() -> (crate::trials::TrialBests, Vec<crate::postcard::Postcard>) {
    let bests = crate::trials_gallery::fixture_bests("several");
    let cards = crate::trials_gallery::postcards_matching(&bests, crate::postcard::fixtures());
    (bests, cards)
}

// ---------------------------------------------------------------------------
// Lobby-side pictures (no game world: a headless renderer and the menu's own draw)
// ---------------------------------------------------------------------------

fn new_renderer(w: u32, h: u32) -> Renderer {
    // The game's own tiles (the Cider Hill look over the procedural set), as the
    // live renderer uploads them: not the bare procedural set.
    let textures = crate::texture_registry::base_textures();
    let mut r = pollster::block_on(Renderer::new_headless(w, h, &textures));
    r.egui.upload_block_textures(&r.device, &r.queue, &textures, 16);
    r.egui.ctx.global_style_mut(|s| {
        s.animation_time = 0.0;
        // A scroll lands in the next frame, so a "-bottom" picture shows the bottom.
        s.scroll_animation = egui::style::ScrollAnimation::none();
    });
    r
}

fn menu_png(r: &mut Renderer, path: &str, menu: &mut crate::menu::MenuState, passes: usize) {
    for _ in 0..passes {
        r.render_menu_to_png(path, |ctx| {
            let _ = crate::menu::draw_main_menu(ctx, menu);
        });
    }
    eprintln!("LOOKSHOT {path}");
}

fn scratch() -> String {
    std::env::temp_dir().join("trials-look-pass.png").display().to_string()
}

fn gallery_menu(bests: &crate::trials::TrialBests, cards: &[crate::postcard::Postcard]) -> crate::menu::MenuState {
    let mut menu = crate::sample_menu_state();
    menu.trials_gallery.open_with(bests.clone(), cards.to_vec());
    menu
}

fn gallery_part(out: &str) {
    let (bests, cards) = fixture();
    let d = sub(out, "gallery");
    for (name, (w, h)) in [("desktop", DESKTOP), ("tablet", TABLET), ("phone", PHONE)] {
        // The page as a player first sees it, then scrolled to the last shelf.
        let mut r = new_renderer(w, h);
        let mut menu = gallery_menu(&bests, &cards);
        menu_png(&mut r, &format!("{d}/gallery-{name}-top.png"), &mut menu, 3);
        let lens = menu.trials_gallery.row_lens();
        menu.trials_gallery.focus_card(lens.len() - 1, 0);
        menu_png(&mut r, &format!("{d}/gallery-{name}-bottom.png"), &mut menu, 3);
        // Every card at least once: a page tall enough for every shelf, each shelf
        // scrolled in turn (the scroll of a shelf stays where the last focus left it).
        let mut r = new_renderer(w, TALL);
        let mut menu = gallery_menu(&bests, &cards);
        let per_view = (((w as f32 - 30.0) / 216.0).floor() as usize).max(1);
        let groups = lens.iter().copied().max().unwrap_or(1).div_ceil(per_view);
        for g in 0..groups {
            for (row, &n) in lens.iter().enumerate() {
                if n > 0 {
                    menu.trials_gallery.focus_card(row, ((g + 1) * per_view - 1).min(n - 1));
                    menu_png(&mut r, &scratch(), &mut menu, 1);
                }
            }
            menu_png(&mut r, &format!("{d}/gallery-{name}-full-{}.png", g + 1), &mut menu, 2);
        }
    }

    // Each shelf header and its glyph.
    let dh = sub(out, "shelves");
    let mut r = new_renderer(420, 90);
    for spec in crate::trials_gallery::row_specs() {
        let kind = spec.kind;
        let slug = match kind {
            crate::trials_gallery::RowKind::Clock => "clock".to_string(),
            crate::trials_gallery::RowKind::Shelf(t) => t.label().to_lowercase(),
        };
        for _ in 0..2 {
            r.render_menu_to_png(&format!("{dh}/shelf-{slug}.png"), |ctx| {
                crate::trials_gallery_ui::shots::paint_shelf_header(ctx, kind)
            });
        }
    }

    // The hero view of every trial at desktop size, and of six at phone size.
    let dh = sub(out, "hero");
    let dp = sub(out, "hero-phone");
    let rows = crate::trials_gallery::build_rows_with(&bests, true);
    let keys: Vec<(String, &'static str)> =
        rows.iter().flat_map(|r| r.cards.iter().map(|c| (c.key.clone(), c.token))).collect();
    let mut rd = new_renderer(DESKTOP.0, DESKTOP.1);
    for (key, token) in &keys {
        let mut menu = gallery_menu(&bests, &cards);
        menu.trials_gallery.focus_hero(key);
        menu_png(&mut rd, &format!("{dh}/hero-{token}.png"), &mut menu, 3);
    }
    let mut rp = new_renderer(PHONE.0, PHONE.1);
    for (key, token) in keys.iter().filter(|(_, t)| {
        ["kill", "sprint", "grey-quarry", "wind-turbine", "craft", "scavenger"].contains(t)
    }) {
        let mut menu = gallery_menu(&bests, &cards);
        menu.trials_gallery.focus_hero(key);
        menu_png(&mut rp, &format!("{dp}/hero-{token}.png"), &mut menu, 3);
    }

    // The J board as it opens (lobby-side, so it is shot with the gallery).
    for (name, (w, h)) in [("desktop", DESKTOP), ("phone", PHONE)] {
        let rows = crate::challenge_board_ui::board_rows(&bests);
        let mut r = new_renderer(w, h);
        let path = format!("{}/board-{name}.png", sub(out, "board"));
        for _ in 0..3 {
            r.render_menu_to_png(&path, |ctx| crate::trials_gallery_ui::shots::paint_board(ctx, &rows, None));
        }
        let running = rows.get(2).map(|row| row.display.clone()).unwrap_or_default();
        let path = format!("{}/board-{name}-running.png", sub(out, "board"));
        for _ in 0..3 {
            r.render_menu_to_png(&path, |ctx| {
                crate::trials_gallery_ui::shots::paint_board(ctx, &rows, Some((running.as_str(), (1, 3), 42)))
            });
        }
        eprintln!("LOOKSHOT {path}");
    }

    // The home page, and its Trials tile with and without "Play again".
    let dt = sub(out, "home");
    for (name, (w, h)) in [("desktop", DESKTOP), ("phone", PHONE)] {
        let mut r = new_renderer(w, h);
        let mut menu = crate::sample_menu_state();
        menu.page = crate::menu::LobbyPage::Home;
        menu_png(&mut r, &format!("{dt}/home-{name}.png"), &mut menu, 3);
    }
    let again = crate::trials_gallery::title_of_token("kill").expect("a title");
    for (name, (w, h), size) in [
        ("desktop", (520u32, 330u32), egui::vec2(492.0, 300.0)),
        ("phone", (390, 210), egui::vec2(358.0, 180.0)),
    ] {
        let mut r = new_renderer(w, h);
        for (label, again) in [("fresh", None), ("play-again", Some(again.as_str()))] {
            for _ in 0..2 {
                r.render_menu_to_png(&format!("{dt}/trials-tile-{name}-{label}.png"), |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(crate::brand::DEEP_FRONTIER).inner_margin(14.0))
                        .show(ctx, |ui| {
                            let _ = crate::trials_gallery_ui::draw_trials_tile(ui, size, 1.0, again);
                        });
                });
            }
        }
    }
}

fn cards_part(out: &str) {
    let (bests, _) = fixture();
    let d = sub(out, "cards");
    let rows = crate::trials_gallery::build_rows_with(&bests, true);
    let mut r = new_renderer(200, 104);
    for card in rows.iter().flat_map(|r| r.cards.iter()) {
        for _ in 0..2 {
            r.render_menu_to_png(&format!("{d}/{}.png", card.token), |ctx| {
                let icons = crate::egui_integration::block_texture_handles(ctx);
                crate::trials_gallery_ui::shots::paint_card_art_alone(ctx, card, &icons);
            });
        }
    }
    eprintln!("LOOKSHOT {} cards", rows.iter().map(|r| r.cards.len()).sum::<usize>());
}

fn album_part(out: &str) {
    let (bests, fixture_cards) = fixture();
    // Real postcards when the trial part has just taken some (it runs first), so the
    // album is judged on photographs the game made; the drawn fixtures otherwise.
    // The newest real one for each trial (earlier runs leave more in the lane's
    // profile), and the drawn fixtures for trials with none.
    let mut cards: Vec<crate::postcard::Postcard> = Vec::new();
    for c in crate::postcard::load_all() {
        if !cards.iter().any(|k| k.token == c.token) {
            cards.push(c);
        }
    }
    let real: Vec<String> = cards.iter().map(|c| c.token.clone()).collect();
    cards.extend(fixture_cards.into_iter().filter(|c| !real.contains(&c.token)));
    let d = sub(out, "album");
    for (name, (w, h)) in [("desktop", DESKTOP), ("tablet", TABLET), ("phone", PHONE)] {
        let mut r = new_renderer(w, h);
        let mut menu = gallery_menu(&bests, &cards);
        menu.trials_gallery.open_album();
        menu_png(&mut r, &format!("{d}/album-{name}.png"), &mut menu, 3);
        menu.trials_gallery.enlarge_first_postcard();
        menu_png(&mut r, &format!("{d}/album-{name}-postcard.png"), &mut menu, 3);
    }
    // The album is a scrolling page: a tall one shows every postcard.
    let mut r = new_renderer(DESKTOP.0, TALL);
    let mut menu = gallery_menu(&bests, &cards);
    menu.trials_gallery.open_album();
    menu_png(&mut r, &format!("{d}/album-desktop-full.png"), &mut menu, 3);
}

// ---------------------------------------------------------------------------
// In-game pictures
// ---------------------------------------------------------------------------

fn boot(tag: &str, (w, h): (u32, u32)) -> HeadlessGame {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world_sized(tag, w, h, crate::local_routing::LocalRouting::Standalone);
    let mut g = GraphicsSettings::from_preset(GraphicsPreset::High);
    g.controls_card_seen = true;
    g.show_debug_hud = false;
    hg.state.graphics = g;
    hg.state.sync_graphics_to_engine();
    hg.state.renderer.egui.ctx.global_style_mut(|s| s.animation_time = 0.0);
    // The live renderer uploads the block and item pictures for its menus and
    // cards (`Renderer::new`); the headless one skips it, which drew the
    // island's doorway card as grey boxes. Upload them as the game does.
    let r = &mut hg.state.renderer;
    r.egui.upload_block_textures(&r.device, &r.queue, &crate::texture_registry::base_textures(), 16);
    hg
}

/// An end card, once its toast has gone and its postcard has had time to develop.
fn end_png(hg: &mut HeadlessGame, path: &str) {
    hg.state.toast = None;
    for _ in 0..20 {
        hg.frames(2);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    hg.state.toast = None;
    hud_png(hg, path);
}

/// The world with the HUD the last frame built, as a player sees it.
fn hud_png(hg: &mut HeadlessGame, path: &str) {
    hg.frames(3);
    std::thread::sleep(std::time::Duration::from_millis(150));
    hg.frames(3);
    // The held item and arm are not what these pictures are of.
    hg.state.renderer.upload_viewmodel_vertices(0, &[]);
    hg.state.renderer.upload_viewmodel_skin_vertices(0, &[]);
    hg.state.renderer.player_gpu[0].viewmodel_vertex_count = 0;
    hg.state.renderer.player_gpu[0].viewmodel_skin_vertex_count = 0;
    hg.state.renderer.render_retained_view_to_png(path);
    eprintln!("LOOKSHOT {path}");
}

fn start_trial(hg: &mut HeadlessGame, def: crate::scenario::ScenarioDef) {
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Abandon, crate::world_exit::ExitTo::Lobby));
    super::trial_start_views::launch(hg, def);
    super::trial_start_views::stream_in(hg);
    settle(hg);
}

fn briefing(hg: &mut HeadlessGame, token: &str) {
    let (intro, _) = match crate::trials_loop::def_for(token) {
        Some(d) if d.trial_race.is_some() => crate::scenario::trial_satoshi(token),
        Some(d) => crate::scenario::trial_satoshi_for_display(&d.display_name),
        None => ("", ""),
    };
    let title = crate::trials_loop::title_for(token).unwrap_or_default();
    hg.state.satoshi_brief =
        Some((title, intro.to_string(), std::time::Instant::now() + std::time::Duration::from_secs(600)));
}

/// HUD badge, Steps panel and Satoshi briefing for a trial that has just started.
fn start_states(hg: &mut HeadlessGame, d: &str, label: &str, token: &str) {
    hg.state.show_objective = false;
    hg.state.satoshi_brief = None;
    hud_png(hg, &format!("{d}/{label}-{token}-1-badge.png"));
    // As a trial starts: Steps open with Satoshi's introduction at their top (every
    // input path), then Steps closed: the introduction was read there, so it is gone.
    briefing(hg, token);
    hg.state.show_objective = true;
    hud_png(hg, &format!("{d}/{label}-{token}-2-steps.png"));
    if label.ends_with("-touch") && token == "first-hearth" {
        let old = hg.state.graphics.large_guide_text;
        hg.state.graphics.large_guide_text = true;
        briefing(hg, token);
        hud_png(hg, &format!("{d}/{label}-{token}-large-steps.png"));
        hg.state.graphics.large_guide_text = old;
    }
    hg.state.show_objective = false;
    hud_png(hg, &format!("{d}/{label}-{token}-3-briefing.png"));
    hg.state.satoshi_brief = None;
}

fn trial_part(out: &str) {
    let (bests, _) = fixture();
    let dh = sub(out, "hud");
    let de = sub(out, "end");
    // Both input paths: a keyboard (or pad) and touch, which lays the top of the
    // screen out round its controls.
    let configs: Vec<(&str, (u32, u32), bool)> = match std::env::var("TRIALS_LOOK_TOUCH").as_deref() {
        Ok("only") => vec![("tablet-touch", TABLET, true), ("phone-touch", PHONE, true)],
        _ => vec![
            ("desktop", DESKTOP, false),
            ("tablet", TABLET, false),
            ("phone", PHONE, false),
            ("tablet-touch", TABLET, true),
            ("phone-touch", PHONE, true),
            ("landscape-touch", (PHONE.1, PHONE.0), true),
        ],
    };
    for (label, size, touch) in configs {
        crate::touch_input::set_touch_device(touch);
        let mut hg = boot(&format!("trials-look-{label}"), size);
        hg.state.trial_bests = bests.clone();

        // A Challenge (Raiders at the Gate), won.
        start_trial(&mut hg, crate::trials_loop::def_for("kill").unwrap());
        start_states(&mut hg, &dh, label, "kill");
        for _ in 0..3 {
            hg.state.fire_challenge(crate::scenario::ChallengeEvent::KillMob);
        }
        end_png(&mut hg, &format!("{de}/{label}-kill-end.png"));
        // The J board, over the arena.
        hg.state.scenario = None;
        let rows = crate::challenge_board_ui::board_rows(&bests);
        let keys = crate::keybindings::Bindings::default();
        let path = format!("{dh}/{label}-board.png");
        hg.state.renderer.upload_viewmodel_vertices(0, &[]);
        for _ in 0..2 {
            hg.state.renderer.render_view_to_png(&path, 0, |ctx, _| {
                let _ = crate::challenge_board_ui::show_challenge_board(ctx, &rows, None, &keys);
            });
        }
        eprintln!("LOOKSHOT {path}");

        // A race (The Sprint): the clock badge, then the race end card.
        start_trial(&mut hg, crate::trials_loop::def_for("sprint").unwrap());
        start_states(&mut hg, &dh, label, "sprint");
        hg.state.trial_outcome = Some(crate::trials::TrialOutcome {
            trial_id: "sprint".to_string(),
            name: "The Sprint".to_string(),
            headline: "0:41.20   \u{2b50} new best!".to_string(),
            is_best: true,
        });
        end_png(&mut hg, &format!("{de}/{label}-sprint-end.png"));
        hg.state.trial_outcome = None;

        // A Bloom trial (First Hearth), carried through its events.
        start_trial(&mut hg, crate::trials_loop::def_for("first-hearth").unwrap());
        start_states(&mut hg, &dh, label, "first-hearth");
        use crate::scenario::ChallengeEvent as Ev;
        hg.state.fire_challenge(Ev::CraftItem { item: crate::item_kind::ItemKind::from_name("hearth") });
        hg.state.fire_challenge(Ev::FoundPlace);
        hg.state.fire_challenge(Ev::PlaceCamp);
        let ended = hg.state.scenario.as_ref().is_some_and(|s| s.is_ended());
        eprintln!("LOOKSHOT first-hearth ended={ended}");
        end_png(&mut hg, &format!("{de}/{label}-first-hearth-end.png"));

        // The Grey Quarry end card, with its flower.
        start_trial(&mut hg, crate::trials_loop::def_for("grey-quarry").unwrap());
        let probe = crate::bloom::ProbeState {
            level: 0.6,
            target: 0.6,
            eco: 0.7,
            people: 0.0,
            stage: crate::bloom::Stage::Alive,
            held_secs: 20.0,
            scanned: true,
        };
        hg.state.scenario.as_mut().unwrap().complete_place(0, &probe);
        end_png(&mut hg, &format!("{de}/{label}-grey-quarry-end.png"));
    }
    crate::touch_input::set_touch_device(false);
}

// ---------------------------------------------------------------------------
// The island
// ---------------------------------------------------------------------------

fn aim3(eye: Vec3, at: Vec3) -> (f32, f32) {
    let d = (at - eye).normalize();
    ((-d.x).atan2(-d.z), d.y.clamp(-1.0, 1.0).asin())
}

fn view_png(hg: &mut HeadlessGame, path: &str, eye: Vec3, at: Vec3, preset: GraphicsPreset) {
    let mut g = GraphicsSettings::from_preset(preset);
    g.controls_card_seen = true;
    g.show_debug_hud = false;
    hg.state.graphics = g;
    hg.state.sync_graphics_to_engine();
    let (yaw, pitch) = aim3(eye, at);
    for _ in 0..4 {
        pose_eye(hg, eye.to_array(), yaw, pitch);
        hg.frames(30);
    }
    settle(hg);
    pose_eye(hg, eye.to_array(), yaw, pitch);
    hg.state.renderer.upload_viewmodel_vertices(0, &[]);
    hg.state.renderer.upload_viewmodel_skin_vertices(0, &[]);
    for _ in 0..2 {
        hg.state.renderer.render_view_to_png(path, 0, |_, _| {});
    }
    eprintln!("LOOKSHOT {path}");
}

/// Nothing opaque stands between a district shot's camera and its doorway.
fn assert_clear_view(hg: &HeadlessGame, eye: Vec3, at: Vec3, what: &str) {
    let len = (at - eye).length();
    let dir = (at - eye) / len;
    let mut t = 0.0;
    while t < len - 0.5 {
        let p = (eye + dir * t).floor().as_ivec3();
        let b = hg.state.world.get_block(p.x, p.y, p.z);
        let def = hg.state.registry.get(b);
        assert!(!def.solid || def.transparent, "{what}: the view to the doorway is blocked by {} at {p}", def.name);
        t += 0.1;
    }
}

fn island_part(out: &str) {
    use crate::trials_island_layout::GROUND_Y;
    let d = sub(out, "island");
    let mut hg = boot("trials-look-island", DESKTOP);
    let mut bests = crate::trials::TrialBests::default();
    for t in tokens() {
        bests.unlocked.insert(t.to_string());
        bests.cards_opened.insert(t.to_string());
    }
    hg.state.trial_bests = bests;
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    super::trials_island::play_from_lobby(&mut hg, crate::scenario::trials_island_def());
    super::trials_island::settle_island(&mut hg);
    hg.state.set_play_mode(crate::play_mode::PlayMode::Creative);
    let layout = hg.state.island.as_ref().unwrap().layout.clone();
    let shape = layout.shape;
    let isle = -(shape.isle_near() as f32);
    let eye_y = (GROUND_Y + 1) as f32 + 1.62;
    let v = Vec3::new;
    let high = GraphicsPreset::High;
    view_png(&mut hg, &format!("{d}/island-landing.png"), v(0.5, eye_y, 0.5), v(0.5, eye_y - 1.5, -30.0), high);
    view_png(
        &mut hg,
        &format!("{d}/island-aerial.png"),
        v(34.0, 190.0, 58.0),
        v(0.0, GROUND_Y as f32, isle / 4.0),
        GraphicsPreset::Ultra,
    );
    view_png(
        &mut hg,
        &format!("{d}/island-bridge.png"),
        v(0.5, eye_y + 3.0, isle + 18.0),
        v(0.5, eye_y, isle - 6.0),
        high,
    );
    // One view inside each district, from in front of its middle doorway.
    let door = |token: &str| {
        let dw = layout.doorway(token).unwrap_or_else(|| panic!("no doorway for {token}")).clone();
        let at = v(
            (dw.open_min[0] + dw.open_max[0]) as f32 / 2.0 + 0.5,
            (GROUND_Y + 2) as f32,
            (dw.open_min[1] + dw.open_max[1]) as f32 / 2.0 + 0.5,
        );
        let f = Vec3::new(-dw.return_yaw.sin(), 0.0, -dw.return_yaw.cos());
        (dw, at, f)
    };
    for (slug, ttype) in [
        ("make", crate::trials::TrialType::Make),
        ("tend", crate::trials::TrialType::Tend),
        ("tech", crate::trials::TrialType::Tech),
        ("brave", crate::trials::TrialType::Brave),
        ("bloom", crate::trials::TrialType::Bloom),
    ] {
        let mut here: Vec<&str> = TRIAL_ORDER
            .iter()
            .filter(|(t, r)| {
                *t == ttype
                    && !matches!(r, TrialRef::Challenge("scavenger"))
                    && layout.doorway(match r {
                        TrialRef::Race(t) | TrialRef::Challenge(t) => t,
                    })
                    .is_some()
            })
            .map(|(_, r)| match r {
                TrialRef::Race(t) | TrialRef::Challenge(t) => *t,
            })
            .collect();
        let token = here.remove(here.len() / 2);
        let (dw, at, f) = door(token);
        // From the walk between this row and the one in front (2.5 back from where a
        // player comes out, so still clear of that row's arch), raised to see the
        // whole arch with its sign and diorama, aimed into the doorway.
        let eye = Vec3::from(dw.return_pos) - f * 2.5 + v(0.0, 5.6, 0.0);
        let aim = at + v(0.0, 2.7, 0.0);
        assert_clear_view(&hg, eye, aim, slug);
        view_png(&mut hg, &format!("{d}/island-district-{slug}.png"), eye, aim, high);
    }
    // Doorway close-ups: the arch and its diorama (the plain one, then with its card open).
    for token in ["craft", "wind-turbine", "sprint"] {
        let (dw, at, f) = door(token);
        let eye = Vec3::from(dw.return_pos) - f * 2.5 + v(0.0, 1.9, 0.0);
        view_png(&mut hg, &format!("{d}/island-doorway-{token}.png"), eye, at - v(0.0, 0.6, 0.0), high);
    }
    // The doorway card: stand in the opening so it opens beside the arch.
    let (dw, _, f) = door("wind-turbine");
    let inside = v(dw.open_min[0] as f32 + 0.5, (GROUND_Y + 1) as f32, dw.open_min[1] as f32 + 0.5);
    {
        let p = &mut hg.state.players[0];
        p.player.pos = inside;
        p.player.velocity = Vec3::ZERO;
        p.camera.yaw = dw.return_yaw;
        p.camera.pitch = -0.1;
        p.camera.position = p.player.eye_pos();
    }
    let _ = f;
    hg.frames(10);
    hud_png(&mut hg, &format!("{d}/island-doorway-card.png"));
}

// ---------------------------------------------------------------------------
// The first view of every trial
// ---------------------------------------------------------------------------

fn start_part(out: &str) {
    let d = sub(out, "start");
    let mut hg = boot("trials-look-start", DESKTOP);
    let mut list: Vec<(String, crate::scenario::ScenarioDef)> =
        tokens().into_iter().map(|t| (t.to_string(), crate::trials_loop::def_for(t).expect("a def"))).collect();
    for t in ["hash-dash", "satori-rush"] {
        list.push((t.to_string(), crate::scenario::named_builtin_def(t).expect("a built-in run")));
    }
    let only: Option<Vec<String>> =
        std::env::var("TRIALS_LOOK_ONLY").ok().map(|v| v.split(',').map(|t| t.trim().to_string()).collect());
    for (token, def) in list.into_iter().filter(|(t, _)| only.as_ref().map_or(true, |o| o.contains(t))) {
        start_trial(&mut hg, def);
        hg.state.renderer.upload_viewmodel_vertices(0, &[]);
        hg.state.renderer.upload_viewmodel_skin_vertices(0, &[]);
        let path = format!("{d}/{token}.png");
        for _ in 0..2 {
            hg.state.renderer.render_view_to_png(&path, 0, |_, _| {});
        }
        eprintln!("LOOKSHOT {path}");
        // A race whose finish gate stands at the launch: the gate, as the runner comes up to it.
        if let Some(at) = hg.state.active_trial.as_ref().filter(|at| at.beacon_base.is_some()) {
            let finish = Vec3::from(at.finish);
            let from = hg.state.players[0].player.pos;
            let back = (Vec3::new(from.x, finish.y, from.z) - finish).normalize_or_zero();
            let eye = finish + back * 11.0 + Vec3::new(0.0, 2.6, 0.0);
            view_png(&mut hg, &format!("{d}/{token}-finish.png"), eye, finish + Vec3::new(0.0, 1.5, 0.0), GraphicsPreset::High);
        }
    }
}

// ---------------------------------------------------------------------------
// The blocks the trials feature
// ---------------------------------------------------------------------------

/// A block close-up in daylight, without the target outline round what is looked at.
fn block_png(hg: &mut HeadlessGame, path: &str, eye: Vec3, target: Vec3) {
    set_time(hg, 12000);
    let (yaw, pitch) = aim3(eye, target);
    for _ in 0..6 {
        pose_eye(hg, eye.to_array(), yaw, pitch);
        hg.frames(20);
    }
    settle(hg);
    pose_eye(hg, eye.to_array(), yaw, pitch);
    hg.state.renderer.upload_viewmodel_vertices(0, &[]);
    hg.state.renderer.upload_viewmodel_skin_vertices(0, &[]);
    hg.state.renderer.player_gpu[0].wire_vertex_count = 0;
    for _ in 0..2 {
        hg.state.renderer.render_view_to_png(path, 0, |_, _| {});
    }
    eprintln!("LOOKSHOT {path}");
}

fn blocks_part(out: &str) {
    use crate::block;
    use crate::item::ItemStack;
    use super::look_gallery::{floor, put, relight, visit};
    const FLOOR_Y: i32 = 200;
    let d = sub(out, "blocks");
    let mut hg = boot("trials-look-blocks", DESKTOP);
    hg.state.set_play_mode(crate::play_mode::PlayMode::Creative);
    settle(&mut hg);
    let at = hg.state.players[0].player.pos;
    let (x0, z0) = (at.x as i32 - 12, at.z as i32 - 4);
    visit(&mut hg, Vec3::new(x0 as f32 + 12.0, 0.0, z0 as f32 + 4.0));
    let mut changes = Vec::new();
    floor(&mut hg, x0 - 2, z0 - 3, 30, 14, &mut changes);
    let y = FLOOR_Y + 1;
    // Placed: the turbine still and turning, the Works machines.
    let placed = [
        (block::WINDMILL, 0),
        (block::WINDMILL_TURNING, 4),
        (block::SAWMILL, 8),
        (block::STONE_MILL, 11),
        (block::BLOOMERY, 14),
    ];
    for (id, dx) in placed {
        put(&mut hg, &mut changes, (x0 + dx, y, z0), id, 0);
    }
    // In item frames on a pillar wall (south faces), the turbine still and turning.
    let frames = [(block::WINDMILL, 18), (block::WINDMILL_TURNING, 21)];
    for (id, dx) in frames {
        put(&mut hg, &mut changes, (x0 + dx, y, z0), block::STONE, 0);
        put(&mut hg, &mut changes, (x0 + dx, y + 1, z0), block::STONE, 0);
        let at = (x0 + dx, y + 1, z0 + 1);
        put(&mut hg, &mut changes, at, block::ITEM_FRAME, 0);
        hg.state.world.set_meta(at, crate::meta::with_facing(0, crate::meta::Facing::South));
        let mut f = crate::item_frame::ItemFrameData::new();
        assert!(f.try_insert(ItemStack::new_block(id, 1)));
        hg.state.world.insert_item_frame(at, f);
    }
    // The Works machines beside an oak log, a row further back, to be told apart
    // from six blocks away.
    for (id, dx) in [(block::OAK_LOG, 8), (block::SAWMILL, 9), (block::STONE_MILL, 10), (block::BLOOMERY, 11)] {
        put(&mut hg, &mut changes, (x0 + dx, y, z0 + 7), id, 0);
    }
    // The still turbine in each of the four facings.
    use crate::meta::Facing;
    for (i, f) in [Facing::North, Facing::East, Facing::South, Facing::West].into_iter().enumerate() {
        put(&mut hg, &mut changes, (x0 + 14 + 3 * i as i32, y, z0 + 8), block::WINDMILL, crate::meta::with_facing(0, f));
    }
    relight(&mut hg, &changes, (x0 - 2, FLOOR_Y, z0 - 3), (x0 + 28, FLOOR_Y + 8, z0 + 12));
    // Dropped: the turbine still and turning, lying on the floor.
    for (i, id) in [block::WINDMILL, block::WINDMILL_TURNING].into_iter().enumerate() {
        crate::entity::spawn_item(
            &mut hg.state.ecs,
            Vec3::new((x0 + 25 + i as i32 * 2) as f32 + 0.5, y as f32, (z0 + 3) as f32 + 0.5),
            ItemStack::new_block(id, 1),
            7 + i as u32,
        );
    }
    hg.ticks(40);
    let c = |dx: f32, dz: f32| Vec3::new(x0 as f32 + dx, y as f32 + 0.6, z0 as f32 + dz + 0.5);
    let up = Vec3::new(0.0, 0.5, 0.0);
    let shots: Vec<(&str, Vec3, Vec3)> = vec![
        ("wind-turbine-still-a", c(2.3, -2.2) + up, c(0.5, 0.2)),
        ("wind-turbine-still-b", c(-1.4, 2.8) + up, c(0.5, 0.2)),
        ("wind-turbine-turning-a", c(6.3, -2.2) + up, c(4.5, 0.2)),
        ("wind-turbine-turning-b", c(2.6, 2.8) + up, c(4.5, 0.2)),
        ("works-sawmill", c(9.6, -2.4) + up, c(8.5, 0.0)),
        ("works-stone-mill", c(12.6, -2.4) + up, c(11.5, 0.0)),
        ("works-bloomery", c(15.6, -2.4) + up, c(14.5, 0.0)),
        ("works-lineup", c(11.5, -6.5) + Vec3::new(0.0, 2.2, 0.0), c(11.5, 0.0)),
        ("wind-turbine-in-frame-still", c(18.5, 3.2) + up, c(18.5, 1.0) + up),
        ("wind-turbine-in-frame-turning", c(21.5, 3.2) + up, c(21.5, 1.0) + up),
        ("wind-turbine-dropped-still", c(25.5, 6.0) + Vec3::new(0.0, 0.9, 0.0), c(25.5, 3.0)),
        ("wind-turbine-dropped-turning", c(27.5, 6.0) + Vec3::new(0.0, 0.9, 0.0), c(27.5, 3.0)),
    ];
    for (name, eye, tgt) in shots {
        block_png(&mut hg, &format!("{d}/{name}.png"), eye, tgt);
    }
    // The turbine from every side, close: its rotor faces south (meta 0).
    let hub = Vec3::new(0.0, 0.3, 0.0);
    let around: Vec<(&str, Vec3, Vec3)> = vec![
        ("wind-turbine-front", c(0.5, 3.2) + hub, c(0.5, 0.0) + hub),
        ("wind-turbine-back", c(0.5, -3.2) + hub, c(0.5, 0.0) + hub),
        ("wind-turbine-45", c(2.8, 2.3) + hub, c(0.5, 0.0) + hub),
        ("wind-turbine-side", c(3.4, 0.0) + hub, c(0.5, 0.0) + hub),
        ("wind-turbine-below", c(1.6, 1.6) - Vec3::new(0.0, 0.45, 0.0), c(0.5, 0.0) + Vec3::new(0.0, 0.9, 0.0)),
        ("wind-turbine-far", c(0.5, 9.0) + Vec3::new(0.0, 1.0, 0.0), c(0.5, 0.0) + hub),
        ("wind-turbine-facings", c(18.5, 3.5) + Vec3::new(0.0, 3.2, 0.0), c(18.5, 8.0) + hub),
        ("works-beside-oak-log-6-blocks", c(9.5, 1.0) + Vec3::new(0.0, 0.6, 0.0), c(9.5, 7.0)),
        ("works-close", c(9.5, 4.8) + Vec3::new(0.0, 0.5, 0.0), c(9.5, 7.0)),
        ("wind-turbine-in-frame-close", c(18.5, 2.4) + up, c(18.5, 1.0) + up),
    ];
    for (name, eye, tgt) in around {
        block_png(&mut hg, &format!("{d}/{name}.png"), eye, tgt);
    }
    // The turning turbine a few ticks on: a second phase of the rotor.
    hg.ticks(9);
    block_png(&mut hg, &format!("{d}/wind-turbine-turning-a-later.png"), c(4.5 + 2.3, -2.2), c(4.5, 0.0));
    // The turning rotor at successive frames, front, back and at 45 degrees.
    for k in 0..4 {
        hg.ticks(1 + 2 * k);
        let tag = format!("f{k}");
        block_png(&mut hg, &format!("{d}/wind-turbine-turning-front-{tag}.png"), c(4.5, 3.2) + hub, c(4.5, 0.0) + hub);
        block_png(&mut hg, &format!("{d}/wind-turbine-turning-back-{tag}.png"), c(4.5, -3.2) + hub, c(4.5, 0.0) + hub);
        block_png(&mut hg, &format!("{d}/wind-turbine-turning-45-{tag}.png"), c(6.8, 2.3) + hub, c(4.5, 0.0) + hub);
    }
    // Three still turbines side by side on the back row: open sky, a block
    // straight over it (the parked rotor) and a roof two blocks up (the rotor in
    // the open), from the front and at 45 degrees, then the parked one close.
    let mut roofs = Vec::new();
    let back = 10;
    for (dx, roof) in [(0, None), (3, Some(1)), (6, Some(2))] {
        put(&mut hg, &mut roofs, (x0 + dx, y, z0 + back), block::WINDMILL, 0);
        if let Some(h) = roof {
            put(&mut hg, &mut roofs, (x0 + dx, y + h, z0 + back), block::STONE, 0);
        }
    }
    relight(&mut hg, &roofs, (x0 - 2, FLOOR_Y, z0 + back - 2), (x0 + 8, FLOOR_Y + 4, z0 + back + 2));
    let three: Vec<(&str, Vec3, Vec3)> = vec![
        ("wind-turbine-roofs-front", c(3.5, back as f32 + 7.0) + Vec3::new(0.0, 1.4, 0.0), c(3.5, back as f32) + up),
        ("wind-turbine-roofs-45", c(9.0, back as f32 + 5.5) + Vec3::new(0.0, 1.6, 0.0), c(3.5, back as f32) + up),
        ("wind-turbine-parked-front", c(3.5, back as f32 + 3.2) + hub, c(3.5, back as f32) + hub),
        ("wind-turbine-parked-45", c(5.8, back as f32 + 2.3) + hub, c(3.5, back as f32) + hub),
        ("wind-turbine-parked-side", c(6.4, back as f32) + hub, c(3.5, back as f32) + hub),
        ("wind-turbine-parked-back", c(3.5, back as f32 - 3.2) + hub, c(3.5, back as f32) + hub),
    ];
    for (name, eye, tgt) in three {
        block_png(&mut hg, &format!("{d}/{name}.png"), eye, tgt);
    }
    // In the hand: the still turbine held, first person.
    {
        let p = &mut hg.state.players[0];
        p.inventory.set_slot(0, Some(ItemStack::new_block(block::WINDMILL, 1)));
        p.hotbar_slot = 0;
        p.camera.mode = crate::camera::CameraMode::FirstPerson;
    }
    let (yaw, pitch) = aim3(c(2.0, 4.0) + up, c(2.0, 0.0));
    pose_eye(&mut hg, (c(2.0, 4.0) + up).to_array(), yaw, pitch);
    hg.frames(6);
    let held = format!("{d}/wind-turbine-held.png");
    for _ in 0..2 {
        hg.state.renderer.render_view_to_png(&held, 0, |_, _| {});
    }
    eprintln!("LOOKSHOT {held}");
    set_time(&mut hg, 12000);
}

// ---------------------------------------------------------------------------

#[test]
#[ignore = "needs a GPU adapter holding the atlas; writes the Trials look inventory pictures and sheets"]
fn game_harness_trials_look_inventory() {
    crate::graphics_settings::set_show_every_trial(true);
    let out = out_dir();
    std::fs::create_dir_all(&out).unwrap();
    if want("gallery") {
        gallery_part(&out);
    }
    if want("cards") {
        cards_part(&out);
    }
    // The trial part first: its postcards are the album's photographs.
    if want("trial") {
        trial_part(&out);
    }
    if want("album") {
        album_part(&out);
    }
    if want("island") {
        island_part(&out);
    }
    if want("start") {
        start_part(&out);
    }
    if want("blocks") {
        blocks_part(&out);
    }
    if want("sheets") {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/trials-look/make_sheets.py");
        let status = std::process::Command::new("python3").arg(script).arg(&out).status().expect("python3 runs");
        assert!(status.success(), "make_sheets.py failed");
    }
}
