//! Actual two-controller continuation. No manual Ready, Applied or Imported
//! authority is used. Explicit consent and optional transport delay use the real controllers.
use super::*;
use crate::{
    handover::{
        durable::{MarkerKind, MarkerStore},
        live::{recipient::RecipientStage, source::SourceStage},
    },
    handover_game::{Handover, UiAction},
};

pub(in crate::test_integration) struct Completed {
    pub working: PathBuf,
    pub retained: String,
    pub transfer: [u8; 16],
    pub scope: [u8; 16],
    pub source: GameplayRecord,
    pub recipient: GameplayRecord,
    pub cut_tick: u64,
}
fn source_stage(game: &HeadlessGame) -> Option<SourceStage> {
    match &game.state.handover {
        Some(Handover::Source { session, .. }) => Some(session.stage()),
        _ => None,
    }
}
fn round(source: &mut HeadlessGame, peer: &mut HeadlessGame) {
    source.hosted_ticks(1);
    source.frames(1);
    peer.frames(1);
}
fn projected(record: &GameplayRecord, elapsed: u64) -> GameplayRecord {
    let (mut next, expired) = crate::quest_play::project_timers(record, elapsed);
    if expired {
        next.revision = next.revision.checked_add(1).unwrap();
    }
    next
}
#[track_caller]
pub(in crate::test_integration) fn assert_progress(actual: &GameplayRecord, expected: &GameplayRecord, elapsed: u64) {
    let next = projected(expected, elapsed);
    assert_eq!(actual.quests, next.quests, "exact frozen terms/baselines and honest remaining timers");
    assert_eq!(actual.reputation, next.reputation);
    assert_eq!(actual.kills, next.kills);
    assert_eq!(actual.claims, next.claims);
    assert_eq!(actual.revision, next.revision, "one revision for an actual expiry, never for delivery");
    assert_eq!(actual.tracking, next.tracking);
}
pub(in crate::test_integration) fn transfer(
    source: &mut HeadlessGame,
    peer: &mut HeadlessGame,
    seat: Seat,
    now: fn() -> u64,
) -> Completed {
    transfer_with_custody(source, peer, seat, now, None, false)
}
/// The physical fixture has its own witnesses; the ordinary no-Plan baseline
/// never supplies them. Closing at Prepared exercises the real durable wait.
pub(in crate::test_integration) fn transfer_with_custody(
    source: &mut HeadlessGame,
    peer: &mut HeadlessGame,
    seat: Seat,
    _now: fn() -> u64,
    custody: Option<&custody::Custody>,
    close_prepared: bool,
) -> Completed {
    transfer_control(source, peer, seat, custody, close_prepared, None)
}

/// Exercise the actual prefix and consent in both delayed and ordinary delivery.
pub(in crate::test_integration) fn transfer_with_delay(
    source: &mut HeadlessGame,
    peer: &mut HeadlessGame,
    seat: Seat,
    control: &delay::DelayControl,
    delayed: bool,
) -> Completed {
    transfer_control(source, peer, seat, None, false, Some((control, delayed)))
}

fn transfer_control(
    source: &mut HeadlessGame,
    peer: &mut HeadlessGame,
    seat: Seat,
    custody: Option<&custody::Custody>,
    close_prepared: bool,
    delay: Option<(&delay::DelayControl, bool)>,
) -> Completed {
    // Capture native warning diagnostics; another fixture may already have
    // installed the process logger.
    let _ = env_logger::Builder::new()
        .is_test(true)
        .filter_level(log::LevelFilter::Warn)
        .try_init();
    let mut closed_prepared = false;
    let mut released_delay = false;
    let mut checked_delay = false;
    let deadline = Instant::now() + Duration::from_secs(240);
    loop {
        if matches!(&peer.state.handover, Some(Handover::Recipient(s)) if s.stage() == RecipientStage::AwaitingConsent)
        {
            break;
        }
        round(source, peer);
        assert!(Instant::now() < deadline, "real proposal never reached consent: {:?}", source_stage(source));
    }
    if let Some((control, delayed)) = delay {
        control.arm(delayed);
        // These bytes come from the real authority before it knows consent.
        // The paired baseline performs precisely the same complete round.
        round(source, peer);
        control.assert_prefix();
    }
    let sp = &source.state.hosted_server.as_ref().unwrap().server.players[seat.0];
    assert!(sp.personal_delivery.current(
        sp.personal.as_ref().unwrap(),
        sp.action_frontier.as_ref().unwrap().header(0, 0),
        &sp.window_events
    ));
    assert!(peer.state.remote_client.as_ref().unwrap().handover_authority_settled());
    assert!(peer.state.window_inbox.is_empty());
    // Ordinary subjects drained their completed normal round. A deliberate
    // network-delay subject retains its real prefix below this SAME transport.
    peer.state.handover_consent_shown = Some(web_time::Instant::now() - Duration::from_secs(1));
    peer.state.handover_click = Some(UiAction::Accept);
    peer.frames(1);
    assert!(matches!(&peer.state.handover, Some(Handover::Recipient(s)) if s.stage() == RecipientStage::Draining));
    assert!(!peer.state.remote_client.as_ref().unwrap().is_parked());
    let actual_binding = peer.state.players[0].personal_binding.clone();
    // This is an actual paused joined client. The narrow handover pump must
    // apply the real current snapshot and send its returned Inbox ACK here.
    peer.state.mode = crate::GameMode::Paused { confirm_quit: false, confirm_creative: false };
    let before_native = native(source);
    let before_remote = remote_record(source, seat);
    let before_tick = source.state.tick_counter;
    let scope = source.state.world.quest_scope.unwrap();
    let mut cut = None;
    let mut observed_working = None;
    let mut observed_park = false;
    loop {
        source.hosted_ticks(1);
        source.frames(1);
        // Release the same pre-consent raw prefix at actual host freeze.
        // Frozen now truthfully means the later verified-park/current stage.
        if !released_delay && source.state.hosted_server.as_ref().unwrap().handover_frozen()
            && let Some((control, _)) = delay
        {
            assert_eq!(source_stage(source), Some(SourceStage::AwaitingParked));
            assert!(!peer.state.remote_client.as_ref().unwrap().is_parked());
            control.release();
            released_delay = true;
        }
        if source_stage(source) == Some(SourceStage::Frozen) {
            let hs = source.state.hosted_server.as_ref().unwrap();
            let sp = &hs.server.players[seat.0];
            let current = sp.personal.as_ref().unwrap().record().unwrap();
            assert_progress(&native(source), &before_native, source.state.tick_counter - before_tick);
            assert_progress(&current, &before_remote, source.state.tick_counter - before_tick);
            assert!(sp.personal_delivery.pending.is_some(), "real nonzero timers require a fresh current snapshot");
            assert!(!sp.window_events.is_quiescent());
            if let Some(custody) = custody {
                custody.assert_unchanged(source, peer);
            }
            let tick = source.state.tick_counter;
            let local = native(source);
            let old = peer.state.remote_client.as_ref().unwrap().applied_window_event();
            let expected = sp.personal_delivery.pending.as_ref().map(crate::personal_sync::acknowledgement).unwrap();
            assert!(expected.window_event > old);
            let context = sp.personal.as_ref().unwrap().binding.context();
            for _ in 0..3 {
                source.hosted_ticks(1);
                source.frames(1);
                assert_eq!(source.state.tick_counter, tick);
                assert_eq!(native(source), local, "frozen wall time never consumes common timers");
                assert_eq!(source_stage(source), Some(SourceStage::Frozen));
            }
            peer.frames(1);
            assert!(matches!(peer.state.mode, crate::GameMode::Paused { .. }));
            assert_eq!(
                peer.state.players[0].personal_binding, actual_binding,
                "joined binding is observed, never invented"
            );
            assert_eq!(peer.state.remote_client.as_ref().unwrap().applied_window_event(), expected.window_event);
            let installed = GameplayRecord::from_slot(context, &peer.state.players[0]).unwrap();
            assert_progress(&installed, &current, 0);
            if let Some(custody) = custody {
                custody.assert_unchanged(source, peer);
            }
            // Until the source reads the actual held-link ACK, capture stays
            // blocked despite the recipient's genuine local installation.
            assert_eq!(source_stage(source), Some(SourceStage::Frozen));
            cut = Some((tick, local, current));
        } else if !closed_prepared {
            peer.frames(1);
        }
        if peer.state.remote_client.as_ref().is_some_and(|remote| remote.is_parked()) {
            assert!(!matches!(&peer.state.handover, Some(Handover::Recipient(s)) if s.stage() == RecipientStage::Draining));
            if !checked_delay && let Some((control, _)) = delay {
                control.assert_released();
                checked_delay = true;
            }
            observed_park = true;
        }
        if let Some(Handover::Recipient(s)) = &peer.state.handover {
            if let Some(checkpoint) = s.checkpoint() {
                observed_working = Some(checkpoint.working_world());
            }
        }
        if close_prepared
            && !closed_prepared
            && matches!(&peer.state.handover, Some(Handover::Recipient(s)) if s.stage() == RecipientStage::Prepared)
        {
            if let Some(custody) = custody {
                custody.assert_unchanged(source, peer);
            }
            assert!(peer.state.leave_world(crate::world_exit::SaveChoice::Discard, crate::world_exit::ExitTo::Lobby));
            assert!(peer.state.handover.is_none());
            assert!(matches!(peer.state.mode, crate::GameMode::Menu(_)));
            closed_prepared = true;
        }
        if source_stage(source) == Some(SourceStage::Retired) {
            break;
        }
        if let Some(SourceStage::Aborted(why)) = source_stage(source) {
            panic!("real active carry aborted: {why}");
        }
        assert!(
            source.state.handover.is_some(),
            "actual source ended before retirement: {:?}",
            source.state.toast.as_ref().map(|(text, _)| text)
        );
        assert!(Instant::now() < deadline, "actual active transfer did not retire: {:?}", source_stage(source));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(observed_park, "the same normal recipient actually parked before current capture");
    assert!(delay.is_none() || released_delay, "the real delayed prefix was released at host freeze");
    assert!(delay.is_none() || checked_delay, "the same full prefix reached the normal owner before actual park");
    let (cut_tick, source_record, recipient) = cut.expect("the fresh current fence was observed before capture");
    let Some(Handover::Source { session, .. }) = &source.state.handover else {
        panic!("real source session disappeared");
    };
    let transfer = session.transfer();
    let retained = session.retained_folder().expect("actual source retirement released its retained copy").to_owned();
    let working = observed_working.expect("the actual durable checkpoint was observed before activation");
    let store = MarkerStore::open_existing(working.join("handover")).unwrap();
    while store.read(MarkerKind::Activated, transfer).unwrap().is_none() {
        source.hosted_ticks(1);
        source.frames(1);
        if !closed_prepared {
            peer.frames(1);
        }
        assert!(Instant::now() < deadline, "real durable Prepared/Committed never activated");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!close_prepared || closed_prepared, "actual Prepared close boundary was not reached");
    let proof = crate::handover::live::personal_adapter::proof(&working).unwrap().unwrap();
    assert_eq!(proof.core.transfer, transfer);
    assert_eq!(
        crate::save::read_world_save(&std::fs::read(working.join("world.dat")).unwrap())
            .unwrap()
            .quest_world
            .unwrap()
            .scope,
        scope
    );
    let retained_proof =
        crate::handover::live::personal_adapter::proof(&crate::save::world_dir(&retained)).unwrap().unwrap();
    assert!(retained_proof.is_retained());
    assert_eq!(retained_proof.core, proof.core);
    Completed { working, retained, transfer, scope, source: source_record, recipient, cut_tick }
}
/// Cancel after BOTH current holders were committed, while the real recipient
/// has not applied the fresh fence. Abort resumes from that cut, never old RAM.
pub(in crate::test_integration) fn abort_current_with_custody(
    source: &mut HeadlessGame,
    peer: &mut HeadlessGame,
    seat: Seat,
    custody: &custody::Custody,
) {
    let deadline = Instant::now() + Duration::from_secs(180);
    while !matches!(&peer.state.handover, Some(Handover::Recipient(s)) if s.stage() == RecipientStage::AwaitingConsent)
    {
        round(source, peer);
        assert!(Instant::now() < deadline);
    }
    peer.state.handover_consent_shown = Some(web_time::Instant::now() - Duration::from_secs(1));
    peer.state.handover_click = Some(UiAction::Accept);
    peer.frames(1);
    assert!(matches!(&peer.state.handover, Some(Handover::Recipient(s)) if s.stage() == RecipientStage::Draining));
    assert!(!peer.state.remote_client.as_ref().unwrap().is_parked());
    while source_stage(source) != Some(SourceStage::Frozen) {
        source.hosted_ticks(1);
        source.frames(1);
        if source_stage(source) != Some(SourceStage::Frozen) {
            peer.frames(1);
        }
        assert!(Instant::now() < deadline, "real current cut did not freeze");
    }
    assert!(peer.state.remote_client.as_ref().unwrap().is_parked());
    let tick = source.state.tick_counter;
    let local = native(source);
    let remote = remote_record(source, seat);
    let sp = &source.state.hosted_server.as_ref().unwrap().server.players[seat.0];
    assert!(sp.personal_delivery.pending.is_some());
    assert!(!sp.window_events.is_quiescent());
    custody.assert_unchanged(source, peer);
    for _ in 0..3 {
        source.hosted_ticks(1);
        source.frames(1);
        assert_eq!(source.state.tick_counter, tick);
        assert_eq!(source_stage(source), Some(SourceStage::Frozen));
        assert_eq!(native(source), local);
        custody.assert_unchanged(source, peer);
    }
    source.state.handover_click = Some(UiAction::Cancel);
    source.frames(1);
    assert!(source.state.handover.is_none());
    assert!(!source.state.hosted_server.as_ref().unwrap().handover_frozen());
    while peer.state.handover.is_some() || peer.state.remote_client.as_ref().unwrap().is_parked() {
        round(source, peer);
        assert!(Instant::now() < deadline, "actual abort did not return the SAME held link");
    }
    let current = settle(source, peer);
    assert_eq!(current, seat);
    assert_progress(&native(source), &local, source.state.tick_counter - tick);
    assert_progress(&remote_record(source, seat), &remote, source.state.tick_counter - tick);
    custody.assert_unchanged(source, peer);
    assert!(source.state.players[0].gameplay_carry_complete());
    assert!(source.state.hosted_server.as_ref().unwrap().server.players[seat.0].progression_tracked);
}
/// Reopen `folder` through the real lobby. Returns the tick the world's saved clock carried on from, so
/// [`restored`] can measure the ticks since the reopen.
pub(in crate::test_integration) fn open(game: &mut HeadlessGame, folder: &str) -> u64 {
    assert!(matches!(game.state.mode, crate::GameMode::Menu(_)), "true lobby entry, never direct Loading");
    let _ = crate::handover::live::personal_adapter::take_test_restore_position();
    let meta = crate::save::try_load_world_meta(folder).unwrap();
    // The authority clock is saved with the world (format 60, Spec 02): the
    // reopen carries on from the saved tick (the file the menu load reads,
    // `save::load_world`), it does not restart at 0.
    let saved_tick = crate::save::read_world_save(&std::fs::read(crate::save::world_dir(folder).join("world.dat")).unwrap())
        .unwrap()
        .clock()
        .map_or(0, |clock| clock.tick_counter);
    game.state.pending_menu_action = Some((
        crate::menu::MenuAction::LoadWorld(folder.into(), crate::spawn_pref::SpawnPref::Default),
        web_time::Instant::now(),
    ));
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        game.frames(1);
        if matches!(game.state.mode, crate::GameMode::Playing) {
            break;
        }
        if let crate::GameMode::Menu(menu) = &game.state.mode {
            assert!(menu.notice.is_none(), "actual menu reopen refused: {:?}", menu.notice);
        }
        assert!(Instant::now() < deadline, "actual queued menu reopen never completed");
    }
    assert!(game.state.tick_counter >= saved_tick, "the saved tick carries on");
    let elapsed = game.state.tick_counter - saved_tick;
    assert!(elapsed < 100, "the reopen ran {elapsed} ticks");
    assert_eq!(game.state.world.total_ticks, meta.total_ticks + elapsed);
    let selected = crate::handover::live::personal_adapter::take_test_restore_position()
        .expect("the actual own-carrier menu reopen installed its selected personal record");
    assert_eq!(game.state.players[0].spawn_pos.to_array(), selected.spawn, "menu reopen preserves the selected saved spawn");
    assert_eq!(
        game.state.players[0].player.pos.to_array(),
        selected.local.unwrap_or(selected.spawn),
        "first Playing exposes the selected local position or saved spawn before any movement",
    );
    saved_tick
}
pub(in crate::test_integration) fn promoted(peer: &mut HeadlessGame, transfer: [u8; 16]) -> String {
    if !matches!(peer.state.mode, crate::GameMode::Menu(_)) {
        assert!(peer.state.leave_world(crate::world_exit::SaveChoice::Discard, crate::world_exit::ExitTo::Lobby));
    }
    let marker = format!("activated-{}.dat", hex::encode(transfer));
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        peer.frames(1);
        let crate::GameMode::Menu(menu) = &peer.state.mode else {
            panic!("actual recipient left its lobby");
        };
        if let Some(world) =
            menu.worlds.iter().find(|w| crate::save::world_dir(&w.folder_name).join("handover").join(&marker).is_file())
        {
            return world.folder_name.clone();
        }
        assert!(Instant::now() < deadline, "activated import was not promoted by the real lobby");
        std::thread::sleep(Duration::from_millis(5));
    }
}
pub(in crate::test_integration) fn restored(
    game: &mut HeadlessGame,
    expected: &GameplayRecord,
    scope: [u8; 16],
    owner: [u8; 32],
    opened_at: u64,
) {
    assert!(!game.state.joined());
    assert_eq!(game.state.world.quest_scope, Some(scope));
    let binding = game.state.players[0].personal_binding.as_ref().unwrap();
    assert!(binding.context().participant() == Some(owner), "the actual own participant differs");
    assert!(matches!(binding, GameplayBinding::Imported(_)), "actual checked continuation installed its proof");
    let actual = native(game);
    // The timers ran for the ticks since the reopen; the saved clock carried on
    // from `opened_at` (format 60), it did not restart at 0.
    assert_progress(&actual, expected, game.state.tick_counter - opened_at);
    assert!(game.state.players[0].gameplay_carry_complete());
    eprintln!(
        "D2c3 restored position selection: expected_local={:?}, actual_local={:?}, body={:?}, spawn={:?}, tick={}",
        expected.local.map(|local| local.pos),
        actual.local.map(|local| local.pos),
        game.state.players[0].player.pos,
        game.state.players[0].spawn_pos,
        game.state.tick_counter,
    );
    for accepted in &actual.quests.accepted {
        native_setup::original_dialogue(game, accepted.npc);
    }
}

pub(in crate::test_integration) fn reconnect_progress(
    actual: &GameplayRecord,
    saved: &GameplayRecord,
    maximum_online: u64,
) {
    assert_eq!(actual.quests.accepted, saved.quests.accepted);
    assert_eq!(actual.kills, saved.kills);
    assert_eq!(actual.reputation, saved.reputation);
    assert_eq!(actual.claims, saved.claims);
    for (id, left) in &saved.quests.declines {
        let now = actual.quests.declines.iter().find(|(key, _)| key == id).map_or(0, |(_, n)| *n);
        assert!(
            now <= *left && u64::from(left - now) <= maximum_online,
            "only genuinely connected handshake/play ticks consume an offline holder's decline"
        );
    }
    assert!(actual.quests.declines.iter().all(|(id, _)| saved.quests.declines.iter().any(|(key, _)| key == id)));
    assert!(actual.quests.penalty_left <= saved.quests.penalty_left);
    assert!(u64::from(saved.quests.penalty_left - actual.quests.penalty_left) <= maximum_online);
    assert!(actual.revision >= saved.revision && actual.revision <= saved.revision.saturating_add(1));
}
#[path = "continuation/completion.rs"]
mod completion;
#[path = "continuation/dedicated.rs"]
mod dedicated;
pub(in crate::test_integration) use completion::complete_native_once;
pub(in crate::test_integration) use dedicated::complete_dedicated_and_return;
