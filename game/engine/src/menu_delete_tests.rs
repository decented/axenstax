//! The delete-world dialog, drawn headless through the lobby's own dialog arm: a two-button
//! confirm (Cancel, Delete), no typed name. Cancel has the keyboard focus, so Enter can only
//! cancel; Delete fires on a click or tap and on nothing else, so no run of Enters, Spaces or
//! Tabs can delete a world. Esc cancels; a click outside the card does nothing.
use super::keeps_dialog_tests::texts;
use super::*;

const SIZE: egui::Vec2 = egui::vec2(1280.0, 900.0);
const FOLDER: &str = "doomed-world";

struct Rig {
    ctx: egui::Context,
    state: MenuState,
    _root: crate::save::WorldsRootGuard,
}

impl Rig {
    /// A lobby with one world on disk and its delete dialog open, settled for two frames.
    fn new(tag: &str) -> Rig {
        let root = crate::save::WorldsRootGuard::new(tag);
        let dir = crate::save::world_dir(FOLDER);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("world.dat"), b"precious").unwrap();
        let mut state = MenuState::new();
        assert_eq!(state.worlds[0].folder_name, FOLDER);
        handle_card_action(&mut state, 0, CardAction::Delete);
        let mut rig = Rig { ctx: egui::Context::default(), state, _root: root };
        rig.frame(vec![]);
        rig.frame(vec![]);
        rig
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> (MenuAction, Vec<(String, egui::Pos2)>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        let mut action = MenuAction::None;
        let state = &mut self.state;
        let output = self.ctx.run(input, |ctx| action = draw_main_menu(ctx, state));
        (action, texts(&output))
    }

    fn press(&mut self, key: egui::Key) -> MenuAction {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: Default::default(),
        };
        let (action, _) = self.frame(vec![event(true), event(false)]);
        self.frame(vec![]);
        action
    }

    fn tap(&mut self, at: egui::Pos2) -> MenuAction {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]).0
    }

    fn at(&mut self, label: &str) -> egui::Pos2 {
        let (_, seen) = self.frame(vec![]);
        seen.iter().find(|(t, _)| t == label).unwrap_or_else(|| panic!("no '{label}' drawn: {seen:?}")).1
    }

    fn world_exists(&self) -> bool {
        crate::save::world_dir(FOLDER).join("world.dat").exists()
    }

    fn dialog_open(&self) -> bool {
        matches!(self.state.dialog, MenuDialog::Delete { .. })
    }
}

#[test]
fn the_dialog_asks_the_question_and_has_two_buttons_and_no_text_field() {
    let mut rig = Rig::new("delete-dialog-words");
    let (_, seen) = rig.frame(vec![]);
    let has = |t: &str| seen.iter().any(|(s, _)| s == t);
    assert!(has("Delete this world?"), "{seen:?}");
    // The dialog names the world as the list shows it (this rig writes no meta file, so the
    // list falls back to the folder name).
    let MenuDialog::Delete { world_idx } = rig.state.dialog else { panic!("dialog closed") };
    let listed = rig.state.worlds[world_idx].meta.display_name.clone();
    assert!(has(&format!("Are you sure you want to delete {listed}? This can't be undone.")), "{seen:?}");
    assert!(has("Cancel") && has("Delete"), "{seen:?}");
    assert!(!seen.iter().any(|(s, _)| s.contains("Type ") || s.contains("Delete Forever")), "{seen:?}");
    // Cancel on the left, Delete on the right.
    let (cancel, delete) = (rig.at("Cancel"), rig.at("Delete"));
    assert!(cancel.x < delete.x, "Cancel {cancel:?}, Delete {delete:?}");
    // And the pair sits centred under the title, not against the card's left edge.
    let title = rig.at("Delete this world?");
    let middle = (cancel.x + delete.x) / 2.0;
    assert!((middle - title.x).abs() < 12.0, "buttons centred at {middle}, title at {}", title.x);
}

#[test]
fn enter_pressed_five_times_never_deletes_the_world() {
    let mut rig = Rig::new("delete-dialog-enter");
    for _ in 0..5 {
        let action = rig.press(egui::Key::Enter);
        assert!(!matches!(action, MenuAction::RefreshWorlds), "a delete was run");
    }
    assert!(rig.world_exists(), "Enter deleted the world");
}

#[test]
fn enter_activates_cancel_which_holds_the_focus() {
    let mut rig = Rig::new("delete-dialog-focus");
    rig.press(egui::Key::Enter);
    assert!(!rig.dialog_open(), "Enter did not reach the focused Cancel");
    assert!(rig.world_exists());
}

#[test]
fn moving_the_focus_to_delete_and_pressing_enter_or_space_still_does_not_delete() {
    let mut rig = Rig::new("delete-dialog-tab");
    rig.press(egui::Key::Tab);
    for key in [egui::Key::Enter, egui::Key::Space, egui::Key::Enter] {
        let action = rig.press(key);
        assert!(!matches!(action, MenuAction::RefreshWorlds));
    }
    rig.press(egui::Key::ArrowRight);
    rig.press(egui::Key::Enter);
    assert!(rig.world_exists(), "a keyboard activation of Delete deleted the world");
}

#[test]
fn a_click_on_delete_deletes_the_world() {
    let mut rig = Rig::new("delete-dialog-click");
    let at = rig.at("Delete");
    let action = rig.tap(at);
    assert!(matches!(action, MenuAction::RefreshWorlds), "the lobby was not told to re-list");
    assert!(!rig.world_exists(), "the world is still on disk");
    assert!(matches!(rig.state.dialog, MenuDialog::None));
}

#[test]
fn a_click_on_cancel_keeps_the_world_and_closes_the_dialog() {
    let mut rig = Rig::new("delete-dialog-cancel");
    let at = rig.at("Cancel");
    rig.tap(at);
    assert!(rig.world_exists());
    assert!(!rig.dialog_open());
}

#[test]
fn escape_pressed_while_cancel_has_focus_closes_the_dialog_and_keeps_the_world() {
    // The real routing: egui sees the Escape first (the focused button swallows it), so the
    // lobby's own Escape handler never runs; the dialog has to read the key itself.
    let mut rig = Rig::new("delete-dialog-escape");
    rig.press(egui::Key::Escape);
    assert!(!rig.dialog_open(), "Escape did not close the dialog");
    assert!(rig.world_exists());
}

#[test]
fn escape_with_the_focus_moved_to_delete_cancels_and_never_deletes() {
    let mut rig = Rig::new("delete-dialog-escape-delete");
    rig.press(egui::Key::Tab);
    let action = rig.press(egui::Key::Escape);
    assert!(!matches!(action, MenuAction::RefreshWorlds));
    assert!(!rig.dialog_open());
    assert!(rig.world_exists());
}

#[test]
fn android_back_closes_the_dialog_and_keeps_the_world() {
    // winit reports Back as the logical BrowserBack key; egui sees that, not Escape.
    let mut rig = Rig::new("delete-dialog-back");
    rig.press(egui::Key::BrowserBack);
    assert!(!rig.dialog_open(), "Back did not close the dialog");
    assert!(rig.world_exists());
}

#[test]
fn a_click_outside_the_card_does_nothing() {
    let mut rig = Rig::new("delete-dialog-outside");
    rig.tap(egui::pos2(6.0, 6.0));
    assert!(rig.dialog_open(), "the click outside closed the dialog");
    assert!(rig.world_exists());
}

#[test]
fn a_new_autosave_while_delete_is_open_keeps_both_saves() {
    let mut rig = Rig::new("delete-new-autosave");
    let recovery = save::world_dir(FOLDER).join("autosave");
    std::fs::create_dir(&recovery).unwrap();
    let path = recovery.join("world.dat");
    std::fs::write(&path, b"newer").unwrap();
    let at = rig.at("Delete");
    assert!(matches!(rig.tap(at), MenuAction::None));
    assert!(rig.state.notice.as_deref().unwrap().contains(save::lobby::CHANGED));
    assert!(rig.world_exists());
    assert_eq!(std::fs::read(path).unwrap(), b"newer");
    assert!(!rig.dialog_open());
}

#[cfg(unix)]
#[test]
fn a_replacement_folder_with_identical_save_bytes_survives_delete() {
    let mut rig = Rig::new("delete-replaced");
    let original = save::world_dir("original");
    let folder = save::world_dir(FOLDER);
    std::fs::rename(&folder, &original).unwrap();
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("world.dat"), b"precious").unwrap();
    let at = rig.at("Delete");
    assert!(matches!(rig.tap(at), MenuAction::None));
    assert!(rig.state.notice.as_deref().unwrap().contains(save::lobby::CHANGED));
    for dir in [original, folder] {
        assert_eq!(std::fs::read(dir.join("world.dat")).unwrap(), b"precious");
    }
}

#[test]
fn a_reordered_list_cannot_retarget_delete() {
    let mut rig = Rig::new("delete-reordered");
    let path = save::world_dir("another");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("world.dat"), b"other").unwrap();
    rig.state.worlds = save::list_world_entries();
    rig.state.worlds.sort_by(|a, b| a.folder_name.cmp(&b.folder_name));
    assert_eq!(rig.state.worlds[0].folder_name, "another");
    let (_, seen) = rig.frame(vec![]);
    assert!(seen.iter().any(|(t, _)| t.contains(&format!("delete {FOLDER}?"))));
    let at = rig.at("Delete");
    assert!(matches!(rig.tap(at), MenuAction::None));
    assert!(rig.world_exists() && path.join("world.dat").is_file());
}

#[test]
fn a_save_holding_the_journal_lock_refuses_a_confirmed_delete() {
    let mut rig = Rig::new("delete-busy");
    let _lock = save::try_lock_beside(&save::world_dir(FOLDER)).unwrap().unwrap();
    let at = rig.at("Delete");
    assert!(matches!(rig.tap(at), MenuAction::None));
    assert!(rig.state.notice.as_deref().unwrap().contains("being saved"));
    assert!(rig.world_exists());
}

#[test]
fn changed_cards_cannot_open_an_action_until_the_list_refreshes() {
    let mut rig = Rig::new("delete-stale-list");
    rig.press(egui::Key::Escape);
    std::fs::write(save::world_dir(FOLDER).join("world.dat"), b"later generation").unwrap();
    handle_card_action(&mut rig.state, 0, CardAction::Delete);
    assert!(!rig.dialog_open());
    assert_eq!(rig.state.notice.as_deref(), Some(save::lobby::CHANGED));
    assert!(rig.world_exists());
}

#[test]
fn a_world_with_torn_metadata_refuses_edit_but_can_still_be_deleted() {
    let mut rig = Rig::new("delete-damaged");
    rig.press(egui::Key::Escape);
    let path = save::world_dir(FOLDER).join("world_meta.json");
    std::fs::write(&path, b"{").unwrap();
    rig.state.refresh();
    handle_card_action(&mut rig.state, 0, CardAction::Edit);
    rig.frame(vec![]);
    rig.frame(vec![]);
    let at = rig.at("Save");
    assert!(matches!(rig.tap(at), MenuAction::None));
    assert!(rig.state.notice.as_deref().unwrap().contains("damaged"));
    assert_eq!(std::fs::read(path).unwrap(), b"{");
    handle_card_action(&mut rig.state, 0, CardAction::Delete);
    rig.frame(vec![]);
    rig.frame(vec![]);
    let at = rig.at("Delete");
    assert!(matches!(rig.tap(at), MenuAction::RefreshWorlds));
    assert!(!rig.world_exists());
}

#[test]
fn a_newer_world_can_still_be_deleted_deliberately() {
    let mut rig = Rig::new("delete-newer");
    rig.press(egui::Key::Escape);
    let mut meta = WorldMeta::new("Newer");
    meta.worldgen_version = crate::biome::Generator::ALL.iter().map(|g| g.version()).max().unwrap() + 1;
    save::save_world_meta(FOLDER, &meta).unwrap();
    rig.state.refresh();
    assert!(rig.state.worlds[0].meta.display_name.contains("needs a newer version"));
    handle_card_action(&mut rig.state, 0, CardAction::Delete);
    rig.frame(vec![]);
    rig.frame(vec![]);
    let at = rig.at("Delete");
    assert!(matches!(rig.tap(at), MenuAction::RefreshWorlds));
    assert!(!rig.world_exists());
}

#[test]
fn a_changed_world_cannot_be_renamed_using_an_open_edit_form() {
    let mut rig = Rig::new("edit-replaced");
    rig.press(egui::Key::Escape);
    handle_card_action(&mut rig.state, 0, CardAction::Edit);
    let MenuDialog::Edit { name, .. } = &mut rig.state.dialog else { panic!("no edit") };
    *name = "Wrong world".into();
    let fresh = WorldMeta::new("Replacement");
    save::save_world_meta(FOLDER, &fresh).unwrap();
    let path = save::world_dir(FOLDER).join("world_meta.json");
    let before = std::fs::read(&path).unwrap();
    rig.frame(vec![]);
    rig.frame(vec![]);
    let at = rig.at("Save");
    assert!(matches!(rig.tap(at), MenuAction::None));
    assert!(rig.state.notice.as_deref().unwrap().contains(save::lobby::CHANGED));
    assert_eq!(std::fs::read(path).unwrap(), before);
}

#[test]
fn create_keeps_the_millrace_draft_on_failure_and_reserves_a_new_folder_on_retry() {
    let mut rig = Rig::new("create-retry");
    rig.press(egui::Key::Escape);
    rig.state.dialog = new_create_dialog();
    let MenuDialog::Create { name, seed, world_type, commands_enabled, pace_pick, .. } = &mut rig.state.dialog else { unreachable!() };
    *name = "River".into();
    *seed = "my hidden seed".into();
    *world_type = crate::millrace::OPTION.into();
    *commands_enabled = false;
    *pace_pick = 3;

    let dir = save::world_dir("river");
    rig.frame(vec![]);
    rig.frame(vec![]);
    let at = rig.at("Create & Play");
    // A file where a directory is needed refuses reservation, even as root.
    let file = save::world_dir(FOLDER).join("world.dat");
    let blocked = save::with_worlds_root(&file, || rig.tap(at));
    assert!(matches!(blocked, MenuAction::None));
    assert!(matches!(rig.state.dialog, MenuDialog::Create { failed: true, .. }));
    assert_eq!(std::fs::read(file).unwrap(), b"precious");

    // Reservation can also succeed and the metadata write itself fail.
    rig.frame(vec![]);
    rig.frame(vec![]);
    let at = rig.at("Create & Play");
    crate::save_fence::raise(&dir);
    let failed = rig.tap(at);
    crate::save_fence::lift(&dir);
    assert!(matches!(failed, MenuAction::None), "a failed creation must never load");
    assert!(!dir.exists());
    let MenuDialog::Create { name, seed, world_type, commands_enabled: false, pace_pick: 3, failed: true, .. } = &rig.state.dialog else {
        panic!("lost the form after a refused write");
    };
    assert_eq!((name.as_str(), seed.as_str(), world_type.as_str()), ("River", "my hidden seed", crate::millrace::OPTION));

    // Another copy of the game took the name while this form stayed open.
    save::save_world_meta("river", &WorldMeta::new("Someone else")).unwrap();
    let path = dir.join("world_meta.json");
    let before = std::fs::read(&path).unwrap();
    rig.frame(vec![]);
    rig.frame(vec![]);
    rig.at("Create failed");
    let at = rig.at("Create & Play");
    let MenuAction::LoadWorld(folder, crate::spawn_pref::SpawnPref::Millrace) = rig.tap(at) else { panic!("no retry") };
    assert_eq!(folder, "river_2");
    assert_eq!(std::fs::read(path).unwrap(), before);
    let made = save::peek_world_meta(&folder).unwrap();
    assert_eq!((made.display_name.as_str(), made.pace, made.commands_enabled), ("River", 3, false));
}
