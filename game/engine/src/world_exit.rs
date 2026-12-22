//! Leaving a world — the ONE teardown every exit path goes through.
//!
//! Before this module each way out of a world (Save & Quit, Quit without
//! saving, the Trial "Leave" button, the end cards, the skin-paint hop to the
//! Workshop, the window-close button) did its own subset of the work, and most
//! of them forgot the network: the hosted server, the joined client and online
//! hosting kept running into the next world (audit 2026-09-27, P3). They also
//! disagreed about saving: the close button saved whatever `self.world` held in
//! any mode, and a joined session saved the host's world as a local
//! "remote_game". [`GameState::leave_world`] is now the single exit, and the
//! decisions it makes are the small pure functions below, so they unit-test
//! without a window or a GPU.

use crate::commands::OpLevel;
#[cfg(not(target_arch = "wasm32"))]
use crate::save_failure::SaveFailure;
use crate::scenario::ScenarioDef;
use crate::world::World;

/// What the player asked to happen to the world they are leaving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaveChoice {
    /// Write the world (Save & Quit, Trial Leave, end cards, window close).
    Save,
    /// The player chose to throw the session away ("Quit without saving").
    /// Writes nothing and drops the crash-recovery autosave with it.
    Discard,
    /// Write nothing and touch nothing on disk: the window closing with no
    /// savable world live, or a session ending that the player didn't choose.
    /// The crash-recovery autosave stays for the next load to recover.
    Abandon,
}

/// Where the player lands after [`GameState::leave_world`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExitTo {
    /// Back to the lobby: Leave Trial, the end cards, the J-board arena hop,
    /// the skin-paint hop, a dropped connection. In a showcase kiosk this is
    /// the showcase start (its lobby), never the terminal exit screen.
    Lobby,
    /// The player is done: the pause menu's quit buttons and the window
    /// close. A showcase kiosk dead-ends here (spec 2026-06-19 §10).
    Quit,
}

/// Does this exit end on the showcase kiosk's terminal exit screen? Only an
/// explicit quit does; the in-world hops (J board → arena, end cards) keep
/// the visitor inside the kiosk (review W3 S4).
pub(crate) fn exit_dead_ends(to: ExitTo, showcase_dead_end: bool) -> bool {
    to == ExitTo::Quit && showcase_dead_end
}

/// What kind of world is live. Recorded once, at the Loading → Playing
/// hand-off, and cleared by every exit — so "no live world" (the lobby, the
/// splash, the first Loading frame, after Quit without saving) can never be
/// mistaken for a world to save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorldKind {
    /// The player's own world, saved on this machine.
    Local,
    /// A Trial / Experience arena (the Stash Column launch path).
    Arena,
    /// Someone else's world, joined over the network. Never saved here.
    Joined,
}

/// Classify the world that just finished loading.
pub(crate) fn classify_world(joined: bool, arena: bool) -> WorldKind {
    if joined {
        WorldKind::Joined
    } else if arena {
        WorldKind::Arena
    } else {
        WorldKind::Local
    }
}

/// Does closing the window save? Only while the player is actually in (or
/// paused over) a fully loaded world this machine owns: their own world or a
/// Trial arena (Satori Rush is `Resume`, and `KeepNew` arenas are kept as the
/// player's own worlds — review W3 B1). Never from the lobby, never mid-load,
/// never after "Quit without saving", never a joined session.
pub(crate) fn should_save_on_close(in_world: bool, live: Option<WorldKind>) -> bool {
    in_world && matches!(live, Some(WorldKind::Local | WorldKind::Arena))
}

/// What the window close hands to [`GameState::leave_world`]: a save when
/// there is a world to save, otherwise [`SaveChoice::Abandon`] — a close
/// never throws away the crash-recovery autosave. Every close saves, the one
/// after a failed close-save too: it retries once ([`after_close_save`]).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the web has no close-save
pub(crate) fn close_choice(in_world: bool, live: Option<WorldKind>) -> SaveChoice {
    if should_save_on_close(in_world, live) {
        SaveChoice::Save
    } else {
        SaveChoice::Abandon
    }
}

/// What a window close does once [`GameState::leave_world`] has run its
/// [`close_choice`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the web has no close-save
pub(crate) enum CloseOutcome {
    /// The player left (the save landed, or there was nothing to save): quit.
    Quit,
    /// The close's save failed: stay in the world, with the toast saying why and
    /// what closing again does ([`close_again_hint`]).
    StayToRetry,
    /// The save failed on the close after a failed close too — it was retried
    /// once: quit anyway, by a [`SaveChoice::Abandon`] that keeps the autosave.
    QuitKeepingAutosave,
}

/// [`CloseOutcome`] for a close that left (`left`) or not, given whether the
/// previous close's save had failed with no save landing since
/// (`SessionSaves::close_save_failed`). A save that keeps failing never traps
/// the player in the world with "Quit without saving" as the only way out
/// (review 2026-10-06), and a close never quits without first trying to save
/// (third review, 2026-10-06: the flag used to make every later close quit
/// without even trying, however much was played since).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the web has no close-save
pub(crate) fn after_close_save(left: bool, close_save_failed: bool) -> CloseOutcome {
    match (left, close_save_failed) {
        (true, _) => CloseOutcome::Quit,
        (false, false) => CloseOutcome::StayToRetry,
        (false, true) => CloseOutcome::QuitKeepingAutosave,
    }
}

/// What this session's saves have left the crash-recovery autosave guarding.
/// Cleared on every world entry and exit, and by a committed main save.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SessionSaves {
    /// A manual or periodic attempt failed since the last main save.
    /// The autosave may be the newest copy of the session.
    pub(crate) save_failed: bool,
    /// The world opened from its crash-recovery autosave and no main save has
    /// landed since: with a damaged `world.dat` it is the only good copy.
    pub(crate) opened_from_autosave: bool,
    /// A window close tried to save and failed: the next close tries once more
    /// and quits either way, keeping the autosave if that fails too
    /// ([`after_close_save`]). Cleared by a committed main save.
    pub(crate) close_save_failed: bool,
    /// When the player was last told an autosave was too big to save
    /// (`GameState::autosave_failed`), so the toast comes once every
    /// `server::TOO_BIG_LOG_EVERY`. Cleared by a committed main save.
    pub(crate) too_big_told: Option<web_time::Instant>,
    /// The pause panel retains the last size warning after the toast fades.
    pub(crate) size_notice: Option<crate::save_headroom::Notice>,
    /// What takes the space, for the sentence after `size_notice`'s text.
    pub(crate) size_parts: Option<crate::save_headroom::Breakdown>,
}

impl SessionSaves {
    /// The state a world opens in.
    pub(crate) fn opened(from_autosave: bool) -> Self {
        Self { opened_from_autosave: from_autosave, ..Self::default() }
    }

    /// Record a save of the live world: one that landed supersedes the autosave
    /// (and every reason to guard it); one that failed makes it precious.
    pub(crate) fn note_save(&mut self, landed: bool) {
        if landed {
            *self = Self::default();
        } else {
            self.save_failed = true;
        }
    }

    /// Record a completed save. Only a main save may release the autosave
    /// guard. A periodic save updates the figures quietly within the same
    /// warning band, unless this is the first exact fit.
    pub(crate) fn committed_size(&mut self, bytes: u64, background: bool) -> Option<String> {
        use crate::save_headroom::{Notice, limit};
        let previous = self.size_notice;
        if !background || cfg!(target_arch = "wasm32") {
            self.note_save(true);
        }
        self.too_big_told = None;
        self.size_notice = Notice::committed(bytes, limit());
        self.size_parts = self.size_notice.and(crate::save_headroom::parts_for(bytes));
        if background
            && let (Some(Notice::Near { left: old, .. }), Some(Notice::Near { left, .. })) = (previous, self.size_notice)
            && (left > 0 || old == 0)
        {
            return None;
        }
        if self.size_notice.is_none() && matches!(previous, Some(Notice::Full { .. })) {
            let text = if background { "Autosaved. The world fits again." } else { "Saved. The world fits again." };
            return Some(text.into());
        }
        self.size_notice.map(|n| n.message_with(self.size_parts))
    }

    /// Must "Quit without saving" keep the autosave? Yes after a failed save
    /// (it may hold the session's only copy) or an autosave open (it may be the
    /// world's only good copy).
    pub(crate) fn keeps_autosave(self) -> bool {
        self.save_failed || self.opened_from_autosave
    }
}

/// Is the crash-recovery autosave dropped on leave? Only when it is
/// superseded or unwanted: after a save that actually landed (the loader
/// prefers an autosave, so a stale one would roll the fresh save back), or
/// when the player explicitly chose "Quit without saving" and nothing makes
/// it precious (`keep_autosave`, [`SessionSaves::keeps_autosave`]): after a
/// failed save, or in a session opened from the autosave, a discard keeps it
/// like [`SaveChoice::Abandon`] does (review 2026-10-06 — a save that kept
/// failing funnelled the player into deleting it). Never after a failed save,
/// never on [`SaveChoice::Abandon`] (window close with nothing saved, a dropped
/// connection), never for a joined session (it has none).
pub(crate) fn should_clear_autosave(
    choice: SaveChoice,
    saved: bool,
    live: Option<WorldKind>,
    joined_now: bool,
    keep_autosave: bool,
) -> bool {
    if joined_now || !matches!(live, Some(WorldKind::Local | WorldKind::Arena)) {
        return false;
    }
    match choice {
        SaveChoice::Save => saved,
        SaveChoice::Discard => !keep_autosave,
        SaveChoice::Abandon => false,
    }
}

/// The pause menu's "Quit without saving" button. When that quit keeps the
/// autosave ([`SessionSaves::keeps_autosave`], and one is there — `kept` is its
/// age, e.g. "2 minutes ago"), it says so instead of promising a discard.
pub(crate) fn quit_no_save_label(kept: Option<&str>) -> String {
    match kept {
        Some(age) => format!("Quit — your autosave from {age} is kept"),
        None => "Quit Without Saving".to_string(),
    }
}

/// The "are you sure?" line under that button.
pub(crate) fn quit_no_save_warning(kept: Option<&str>) -> String {
    match kept {
        Some(age) => format!("Anything since your autosave from {age} will be lost."),
        None => "Unsaved progress will be lost!".to_string(),
    }
}

/// Appended to the save-failed toast when a window close's save failed: what
/// closing again does ([`after_close_save`]).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the web has no close-save
pub(crate) fn close_again_hint(kept: Option<&str>) -> String {
    let then = match kept {
        Some(age) => format!("your autosave from {age} is kept."),
        None => "the game quits without saving.".to_string(),
    };
    format!(" Close the window again to try once more and quit — if the save fails again, {then}")
}

/// What the player is told when a save fails — Save, Save & Quit, or any exit
/// that saves. The world on disk is whatever the last save that landed wrote
/// (every writer refuses before it touches anything, or writes tmp + rename), so
/// that copy is safe; the session itself is still in memory, and a failed Save &
/// Quit keeps the player in it to retry (review 2026-10-06: it used to only log).
pub(crate) fn save_failed_toast(why: &str) -> String {
    if crate::save_headroom::size_refusal(why) {
        return format!("{}.", why.trim_end_matches('.'));
    }
    if cfg!(target_arch = "wasm32") {
        return format!("Couldn't save: {}. Your world is still open. Use Save to retry.", why.trim_end_matches('.'));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(plain) = crate::save_failure::Cause::of(why).plain() {
        return plain.to_string();
    }
    format!("Couldn't save: {why}. The world is still open and your last save is safe. Try saving again.")
}

/// How long the save-failure toast stays up.
pub(crate) const SAVE_FAILED_TOAST_SECS: u64 = 10;

/// CP12 (CP10 review MEDIUM-1): the most the exit function waits for a
/// handover Committed still being published (CP9 review MEDIUM-2).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const EXIT_GRACE: std::time::Duration = std::time::Duration::from_secs(10);

/// How long an in-world arena launch waits for the web lobby's world list
/// before it gives up and says so (review W3 S6).
pub(crate) const QUEUED_LAUNCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// What the lobby does with a queued in-world arena launch this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueuedLaunch {
    /// Fire it now, as if the Trials menu's Play had been clicked.
    Fire,
    /// Keep it: the web lobby hasn't listed its worlds yet.
    Wait,
    /// Drop it silently: the player did something else in the lobby first,
    /// so it must never fire into a later, unrelated lobby visit.
    Supersede,
    /// Drop it and tell the player: the lobby list never arrived.
    TimedOut,
}

pub(crate) fn queued_launch_step(
    menu_acted: bool,
    lobby_listed: bool,
    waited: std::time::Duration,
) -> QueuedLaunch {
    if menu_acted {
        QueuedLaunch::Supersede
    } else if lobby_listed {
        QueuedLaunch::Fire
    } else if waited >= QUEUED_LAUNCH_TIMEOUT {
        QueuedLaunch::TimedOut
    } else {
        QueuedLaunch::Wait
    }
}

/// Shown in the lobby when a queued arena launch gave up waiting.
pub(crate) const QUEUED_LAUNCH_TIMED_OUT: &str =
    "That Trial couldn't open — pick it again from Trials.";

/// Shown in the lobby when a Trial's fresh world could not be made ready (the
/// old arena would not go, or the new one's settings would not save).
pub(crate) const ARENA_SETUP_FAILED: &str =
    "That Trial couldn't be set up. Try it again from Trials.";

/// Make a Trial's fresh world ready on disk: remove the old arena first when
/// `wipe` asks, then write the new world's settings. Either failing stops the
/// launch (review 2026-12-19, #8): an old arena left in place would bring its
/// inventory, mobs and ground into the new run, and missing settings lose the
/// trial's world shape and pace. The error is for the log; the player is told
/// [`ARENA_SETUP_FAILED`].
pub(crate) fn prepare_fresh_arena(
    wipe: bool,
    delete: impl FnOnce() -> Result<(), String>,
    write_meta: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if wipe {
        delete().map_err(|e| format!("the old arena would not go: {e}"))?;
    }
    write_meta().map_err(|e| format!("the new arena's settings would not save: {e}"))
}

/// Does [`GameState::leave_world`] write the world? Only when the player chose
/// Save, a world is live, and it is ours to write — a joined session is
/// discarded on leave, whatever was chosen (`joined_now` covers a session
/// whose kind was never recorded because it never finished loading).
pub(crate) fn should_save_on_leave(
    choice: SaveChoice,
    live: Option<WorldKind>,
    joined_now: bool,
) -> bool {
    choice == SaveChoice::Save
        && !joined_now
        && matches!(live, Some(WorldKind::Local | WorldKind::Arena))
}

/// Where a scenario picked from inside a world (the J board, `/scenario`) runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LaunchMode {
    /// Overlay the objective on the current world (touches no inventory).
    InWorld,
    /// Leave (saving) and launch into the scenario's own arena world — the
    /// same path the Trials menu uses.
    Arena,
    /// Refused: the player is in a multiplayer session, and an arena launch
    /// would silently drop them (or their guests) out of it.
    Refused,
}

/// Must `def` start in a fresh world of its own, never on the player's current
/// one? Two reasons, both read off the definition:
/// - it has an `arena`: the blocks, fills, pad and mobs its objective is played
///   on (`trials_lint` checks that an objective's targets are among them) are
///   laid only on a fresh launch, so in place Saddle Up has no horse and no
///   purple patch, and Up and Away no blimp (review 2026-12-19, #1);
/// - it clears or fills the inventory: that is how the J board's "Scavenger"
///   wiped real gear and how a kit Challenge became an infinite item tap
///   (audit 2026-09-27, P3/P7).
pub(crate) fn needs_fresh_world(def: &ScenarioDef) -> bool {
    def.arena.is_some() || crate::scenario::provision_touches_inventory(def)
}

/// Where a scenario picked from inside a world runs. One that needs a fresh
/// world ([`needs_fresh_world`]) is refused in a multiplayer session (an arena
/// hop would drop the player or their guests, and a joined client builds no
/// arena), and otherwise goes to its arena. Only a scenario that needs nothing
/// of its own may overlay the current world.
pub(crate) fn challenge_launch_mode(def: &ScenarioDef, networked: bool) -> LaunchMode {
    if !needs_fresh_world(def) {
        LaunchMode::InWorld
    } else if networked {
        LaunchMode::Refused
    } else {
        LaunchMode::Arena
    }
}

/// What a Challenge's "Try again" does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RetryMode {
    /// Leave (saving) for a fresh run in a fresh arena, as the gallery's Play.
    FreshArena,
    /// Restart the steps where the player stands: an overlay that needs nothing
    /// of its own.
    InPlace,
    /// Refused in plain words: the run needs a fresh world and the session is
    /// networked (no hop without dropping people, and no full reset in place).
    Refused,
}

/// "Try again" for `def`, running in its fresh arena (`fresh_arena`) or as an
/// overlay, in a networked session or not (review 2026-12-19, #3).
pub(crate) fn retry_mode(def: &ScenarioDef, fresh_arena: bool, networked: bool) -> RetryMode {
    if !fresh_arena && !needs_fresh_world(def) {
        RetryMode::InPlace
    } else if networked {
        RetryMode::Refused
    } else {
        RetryMode::FreshArena
    }
}

/// Privilege for a command typed into this machine's chat. In someone else's
/// world the local player is an ordinary player (`/help` and the other
/// `OpLevel::None` commands still work); in their own world they are op, and
/// the world's Commands setting still decides whether chat opens at all.
pub(crate) fn local_command_op_level(joined: bool) -> OpLevel {
    if joined {
        OpLevel::None
    } else {
        OpLevel::Op
    }
}

/// What a joiner is told when it tries to teleport itself (a waypoint jump
/// from the map or `/waypoint tp`): in someone else's world the body is the
/// server's (Spec 04 §5.3.1), and the server takes no teleport from a client
/// yet, so a jump would only be put back.
pub(crate) const JOINED_TELEPORT_REFUSED: &str =
    "Teleporting isn't available when you've joined someone else's world yet.";

/// May this machine's player teleport itself? Not in someone else's world
/// (see [`JOINED_TELEPORT_REFUSED`]).
pub(crate) fn self_teleport_allowed(joined: bool) -> bool {
    !joined
}


/// Is the pause menu's "Switch to Creative" locked? During a creative-locked
/// scenario, always in someone else's world — the host owns the mode, and
/// `/gamemode` is already refused there (review W3 S1) — and while a player here
/// is dead (`anyone_dead`): Creative never cancels a death that has happened, so
/// the death screen's Respawn comes first, as `/gamemode` says.
pub(crate) fn creative_switch_locked(scenario_locks: bool, joined: bool, anyone_dead: bool) -> bool {
    scenario_locks || joined || anyone_dead
}

/// Only slot 0 is networked, so a second local seat is refused while hosting
/// or joined, until multi-local fan-out exists.
pub(crate) fn split_screen_seat_allowed(networked: bool) -> bool {
    !networked
}

/// Why a joined session has ended, if it has: the connection failed, was
/// refused (e.g. an identity-proof mismatch), or was closed. `None` while it
/// is still connecting or connected.
pub(crate) fn connection_end_reason(
    state: &crate::remote_client::ConnectionState,
) -> Option<String> {
    use crate::remote_client::ConnectionState;
    match state {
        ConnectionState::Failed(reason) => Some(reason.clone()),
        ConnectionState::Disconnected => Some("disconnected".to_string()),
        ConnectionState::Connecting | ConnectionState::Connected { .. } => None,
    }
}

/// [`connection_end_reason`] for a live client.
pub(crate) fn remote_session_end_reason(
    client: &crate::remote_client::RemoteClient,
) -> Option<String> {
    connection_end_reason(&client.state)
}

/// The friendly refusal shown when a pad tries to join mid-session online.
pub(crate) const SPLIT_SCREEN_ONLINE_REFUSAL: &str =
    "Split-screen isn't available in a shared world yet — one player per machine online.";

/// The refusal shown when a Challenge that uses the inventory is picked in a
/// multiplayer session.
pub(crate) const ARENA_ONLINE_REFUSAL: &str =
    "This Trial runs in its own world. Leave the shared world first, then start it from Trials.";

/// Reset the per-world `World` fields that `World::clear` keeps. The registries
/// (`override_registry`, `player_wardrobe`, `plan_registry`, micro models) are
/// engine/player content that must survive a world change; everything here is
/// a property of the world being left, and leaking it made the next world
/// inherit the last one's levers, hidden cells, waypoints, Workshop projects,
/// exhibits, scheduled updates and power floods (audit 2026-09-27, P3).
pub(crate) fn clear_per_world_fields(world: &mut World) {
    world.block_meta.clear();
    world.crop_clocks.clear();
    world.scheduler = Default::default();
    world.power = Default::default();
    world.render_hidden.clear();
    world.falling_visuals.clear();
    world.workshop = Default::default();
    world.waypoints.clear();
    world.exhibits.clear();
    world.rigs.clear();
    world.hostile_acts = Default::default();
    world.salt_licks.clear();
    world.tapped_rubber_logs.clear();
    // The chunk files the last world folder held (Spec 02 §8.4).
    world.forget_disk_chunks();
}

/// The wire form of a `/we` region edit: one `BlockChange` per changed cell,
/// carrying the block and meta the host now holds there.
pub(crate) fn region_broadcast(
    world: &World,
    changed: &[[i32; 3]],
) -> Vec<crate::protocol::BlockChange> {
    changed
        .iter()
        .map(|&[x, y, z]| crate::game_loop::broadcast_change(world, x, y, z, world.get_block(x, y, z)))
        .collect()
}

/// Zero every mob's health (the next despawn sweep drops them normally) —
/// `/killall`, applied to whichever sim it is handed.
pub(crate) fn kill_all_mobs(ecs: &mut hecs::World) {
    let mob_ids: Vec<hecs::Entity> = ecs
        .query::<&crate::entity::MobKind>()
        .iter()
        .map(|(id, _)| id)
        .collect();
    for id in mob_ids {
        if let Ok(mut h) = ecs.get::<&mut crate::combat::Health>(id) {
            h.current = 0.0;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn digest(world_dat: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(world_dat).into()
}

/// What a native save takes from the live session beside its world and players,
/// once nothing forbids saving.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct LiveParts {
    pub(crate) quest_world: Option<crate::quest_npcs::QuestWorldSave>,
    pub(crate) clock: crate::sim_clock::SavedClock,
    pub(crate) pets: Vec<crate::save::SavedTamedPet>,
    pub(crate) carts: Vec<crate::save::SavedCart>,
}

#[cfg(not(target_arch = "wasm32"))]
enum NativeSave {
    Manual,
    Autosave,
}

impl crate::GameState {
    /// Include all the early refusals in the attempt. Even a failure *before*
    /// encoding can leave the autosave as this session's only recovery copy.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn save_live_world(&mut self) -> Result<(), String> {
        self.save_live_world_sorted().map_err(String::from)
    }

    /// [`Self::save_live_world`], `Err` only when the world on disk is as it was (`SaveFailure::landed`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn save_live_world_landed(&mut self) -> Result<(), String> {
        SaveFailure::landed(self.save_live_world_sorted())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_live_world_sorted(&mut self) -> Result<(), SaveFailure> {
        // An autosave under way goes first, so this save knows every file it wrote. If it
        // failed, this save's own answer is the one the player needs.
        if let Some(Err(why)) = self.join_background_save() {
            self.session_saves.note_save(false);
            log::error!("The autosave before this save failed: {why}");
        }
        self.write_native_save(NativeSave::Manual)
            .map(|bytes| self.saved_size(bytes, false))
            .inspect_err(|e| {
                self.session_saves.note_save(false);
                log::error!("Save failed: {e:?}");
            })
    }

    /// Background saves never clear a failed manual save's recovery guard. Returns
    /// once this moment is taken: the save goes on without the game
    /// (`background_save.rs`), and how it went is told at a later frame.
    pub(crate) fn autosave_live_world(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        match self.start_background_save() {
            Ok(true) => {}
            // Too large to copy, so the player waits for it, as they do for a manual save.
            Ok(false) => match self.write_native_save(NativeSave::Autosave) {
                Ok(bytes) => self.saved_size(bytes, true),
                Err(why) => self.autosave_failed(&String::from(why)),
            },
            Err(why) => self.autosave_failed(&why),
        }
        #[cfg(target_arch = "wasm32")]
        self.request_web_save(crate::web_save::Request::Background);
    }

    /// The refusals every native save starts with, then its parts of this moment.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn live_parts(&self) -> Result<LiveParts, String> {
        if self.handover_freezes_world() {
            return Err(crate::handover::live::copy::SAVE_PAUSED.to_string());
        }
        // A handover retirement (or an unreadable record) forbids either writer.
        crate::handover::live::authority::open_guard(&crate::save::world_dir(&self.world_name)).map_err(|r| r.0.to_string())?;
        self.preflight_personal_local()?;
        Ok(LiveParts {
            quest_world: crate::quest_npcs::capture(self.world.quest_scope, &self.ecs)?,
            clock: self.clock_to_save(),
            pets: crate::save::tamed_mobs_to_saved(&self.ecs)?,
            carts: crate::save::carts_to_saved(&self.ecs),
        })
    }

    /// One preflight, capture and host commit path for both native writers. Only a manual save's failure is sorted by
    /// what the disk holds: that takes a digest of the whole `world.dat`, which a background save would pay for at
    /// every turn and nobody reads.
    #[cfg(not(target_arch = "wasm32"))]
    fn write_native_save(&self, kind: NativeSave) -> Result<u64, SaveFailure> {
        #[cfg(test)]
        let _save = crate::save_transaction::rehearsal_timing::span("native save");
        let LiveParts { quest_world, clock, pets, carts } = self.live_parts()?;
        let sorts = matches!(kind, NativeSave::Manual);
        let writer = match kind {
            NativeSave::Manual => crate::save::save_world_superseding_autosave_with,
            NativeSave::Autosave => crate::save::autosave_world_with,
        };
        // Both native writers pass the actual world.dat to this hook.
        // Keep the count private until the entire commit (joiners too) lands.
        let mut bytes = 0;
        let mut wrote = None;
        let mut save = |before_commit: &mut crate::save::BeforeCommit<'_>| writer(
            &self.world_name, &self.world, &self.players, self.biome_gen.seed,
            &carts, &pets, quest_world.as_ref(), Some(&clock), &mut |encoded| {
                bytes = encoded.len() as u64;
                wrote = sorts.then(|| digest(encoded));
                before_commit(encoded)
            },
        );
        let saved = match &self.hosted_server {
            // The save guard must run before settling the joiner stage (Spec 02 §8.4).
            Some(h) => h.server.save_with_joiners(
                || crate::save::check_world_save_size(
                    &self.world, &self.players, self.biome_gen.seed,
                    &carts, &pets, quest_world.as_ref(), Some(&clock),
                ),
                save,
            ),
            None => save(&mut |_| Ok(())),
        };
        match saved {
            Ok(()) => Ok(bytes),
            Err(why) => {
                let dir = crate::save::world_dir(&self.world_name);
                Err(SaveFailure::sorted(&dir, |held| wrote.is_some_and(|w| w == digest(held)), why))
            }
        }
    }

    /// A size measurement belongs to a committed local save. It tells us
    /// nothing about available disk space or the browser's storage quota.
    pub(crate) fn saved_size(&mut self, bytes: u64, background: bool) {
        // Browser saves commit asynchronously. This is the completion site,
        // and its request identifies manual saves (including save-and-leave).
        #[cfg(target_arch = "wasm32")]
        if !background {
            self.trial_cue(crate::game_sounds::events::SAVE_OK);
        }
        if let Some(message) = self.session_saves.committed_size(bytes, background) {
            self.toast = Some((
                message,
                web_time::Instant::now() + std::time::Duration::from_secs(SAVE_FAILED_TOAST_SECS),
            ));
        }
    }

    /// The age of the crash-recovery autosave a "Quit without saving" would
    /// keep (`None` when that quit drops it, or there is none).
    pub(crate) fn kept_autosave_age(&self) -> Option<String> {
        if self.persists_locally() && self.session_saves.keeps_autosave() {
            crate::save::autosave_age(&self.world_name)
        } else {
            None
        }
    }

    /// A background autosave failed. The save guard's refusal (Spec 02 §8.4) is shown
    /// to the player as a toast, once every `server::TOO_BIG_LOG_EVERY` while the
    /// world stays too big (every autosave still tries, and the first that fits
    /// lands). Other refusals also reach the player, once per failed attempt.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn autosave_failed(&mut self, why: &str) {
        self.session_saves.note_save(false);
        if !why.starts_with(crate::save_format::TOO_BIG_TO_SAVE) {
            log::error!("Autosave failed: {why}");
            self.show_save_failed(why);
            return;
        }
        let now = web_time::Instant::now();
        if self
            .session_saves
            .too_big_told
            .is_some_and(|at| now.duration_since(at) < crate::server::TOO_BIG_LOG_EVERY)
        {
            log::debug!("Autosave refused again: {why}");
            return;
        }
        self.session_saves.too_big_told = Some(now);
        log::error!("Autosave refused: {why}");
        self.show_save_failed(why);
    }

    /// Tell the player a save failed (see [`save_failed_toast`]).
    pub(crate) fn show_save_failed(&mut self, why: &str) {
        let mut message = save_failed_toast(why);
        if crate::save_headroom::size_refusal(why) {
            let notice = crate::save_headroom::Notice::refused(&self.players);
            self.session_saves.size_notice = Some(notice);
            self.session_saves.size_parts = crate::save_headroom::parts_for_refusal();
            message.push(' ');
            message.push_str(&notice.advice());
            if let Some(parts) = self.session_saves.size_parts {
                message.push(' ');
                message.push_str(&parts.sentence());
            }
        } else {
            // A different problem now blocks the retry. Do not leave the
            // previous size advice beside the new error.
            self.session_saves.size_notice = None;
            self.session_saves.size_parts = None;
        }
        self.toast = Some((
            message,
            web_time::Instant::now() + std::time::Duration::from_secs(SAVE_FAILED_TOAST_SECS),
        ));
    }

    /// The pause menu's Save: write the world in place and stay paused. The
    /// crash-recovery autosave is cleared only once the save landed (it used to
    /// be cleared even after a failed save, leaving neither copy of the
    /// session); a failure says why. A joined session never writes a local save
    /// (no "remote_game" folder) — the host owns that world.
    pub(crate) fn pause_save(&mut self) {
        if self.persists_locally() {
            #[cfg(not(target_arch = "wasm32"))]
            match self.save_live_world() {
                Ok(()) => self.trial_cue(crate::game_sounds::events::SAVE_OK),
                Err(why) => {
                    self.show_save_failed(&why);
                    self.trial_cue(crate::game_sounds::events::SAVE_FAILED);
                }
            }
            #[cfg(target_arch = "wasm32")]
            self.request_web_save(crate::web_save::Request::InPlace);
        }
        // Spec 40 persistence — flush the player wardrobe so the latest pin/edit
        // is never lost (the debounce may not have fired yet). Best-effort;
        // native writes a profile file, WASM the Stash.
        if self.wardrobe_dirty {
            self.wardrobe_dirty = false;
            self.wardrobe_save_counter = 0;
            crate::wardrobe_store::save(self.world.player_wardrobe.set());
        }
    }

    /// Whether this session may write anything under `worlds/<world_name>`. A
    /// joined session never does: no autosave, no close-save, no meta, no
    /// "remote_game" folder.
    pub(crate) fn persists_locally(&self) -> bool {
        self.remote_client.is_none()
    }

    /// The one way out of a world. Saves (when `save` says so and the world is
    /// ours), flushes the global wardrobe, tears down every network role this
    /// machine held — hosted server, joined client, online host/rendezvous —
    /// clears the session overlays (scenario, Trial, board) and anything
    /// queued to fire in the lobby, and goes `to` the lobby or — for a quit in
    /// a showcase kiosk — the dead-end exit screen. The world data itself is
    /// wiped by `reset_for_world_change` on the next entry, which every load
    /// path runs before reading the new world in.
    ///
    /// Returns whether the player left. A save that FAILS ends nothing: the
    /// player stays in the world — still live, nothing torn down — with a toast
    /// saying why, so the session can be saved again, or left with "Quit
    /// without saving" or a second window close (which retries the save once,
    /// [`GameState::close_window`]) — both of which then KEEP the
    /// crash-recovery autosave ([`SessionSaves`]; review 2026-10-06: a failed
    /// Save & Quit used to only log, then leave, losing the session in
    /// silence). Callers that hop somewhere after leaving must not hop on
    /// `false`.
    pub(crate) fn leave_world(&mut self, save: SaveChoice, to: ExitTo) -> bool {
        self.leave_then(save, to, |_| {})
    }

    /// Keep a requested hop with the save that owes it. Native saves complete
    /// here. Browser saves run the continuation only after IndexedDB commits.
    /// A deferred leave returns false because the world is still live.
    pub(crate) fn leave_then(
        &mut self,
        save: SaveChoice,
        to: ExitTo,
        after: impl FnOnce(&mut Self) + 'static,
    ) -> bool {
        #[cfg(target_arch = "wasm32")]
        if should_save_on_leave(save, self.live_world, self.remote_client.is_some()) {
            self.request_web_save(crate::web_save::Request::Leave(to, Box::new(after)));
            return false;
        }
        // Before anything is decided or torn down: whether an autosave failed says
        // whether leaving without saving may delete the one there is.
        #[cfg(not(target_arch = "wasm32"))]
        self.finish_background_save();
        // CP7 review HIGH-1: a world this machine's handover retired is no
        // longer its to save: the leave writes nothing and touches nothing on
        // disk (`Abandon`, stricter than `Discard`, which deletes the
        // autosave), and tears the world, its HostedServer and the online
        // host down. Nothing on the way out unfreezes it.
        #[cfg(not(target_arch = "wasm32"))]
        let save = if self.source_handover_retired() { SaveChoice::Abandon } else { save };
        // Guardian copy (GC-1): queue a partial batch without blocking world leave.
        #[cfg(not(target_arch = "wasm32"))]
        self.guardian_copy.flush();
        // World handover first: a source handover is cancelled while its world
        // and link still exist (pre-retirement, so play would resume), which
        // also lifts the freeze before the save below.
        #[cfg(not(target_arch = "wasm32"))]
        let handover_notice = self.handover_on_leave();
        #[cfg(target_arch = "wasm32")]
        let handover_notice: Option<String> = None;
        let live = self.live_world;
        let joined = self.remote_client.is_some();
        let saved = should_save_on_leave(save, live, joined);
        #[cfg(not(target_arch = "wasm32"))]
        if saved {
            match self.save_live_world() {
                Ok(()) => self.trial_cue(crate::game_sounds::events::SAVE_OK),
                Err(why) => {
                    self.show_save_failed(&why);
                    self.trial_cue(crate::game_sounds::events::SAVE_FAILED);
                    return false;
                }
            }
        }
        self.live_world = None;
        #[cfg(target_arch = "wasm32")]
        { self.web_save = Default::default(); }
        // Tier 3 S11 H3b-2 — the visit ends here: a Plan file picker still open changes nothing after it.
        #[cfg(not(target_arch = "wasm32"))]
        self.plan_files.new_visit();
        // Tier 3 S9-3 — and a Great Works window opened in it belongs to nobody.
        self.works_windows.new_visit();
        for seat in &mut self.players {
            seat.open_work_stone = None;
            // S9 merge review — and a joined Work window: its view ends with the connection below.
            seat.open_joined_work = None;
        }
        // Tier 3 S12a (D11) — a gate event not acted on belongs to the world being left.
        self.gate_trigger = None;
        // Fix round 2 (R1-M3) — and a "Ride on to <name>?" prompt left unanswered (its quiet time stands).
        #[cfg(not(target_arch = "wasm32"))]
        self.far_ride_ask.tick(None, web_time::Instant::now());
        // The crash-recovery copy: dropped only once a save superseded it or
        // the player chose to discard a session whose autosave nothing guards —
        // never by a close or a lost connection.
        if should_clear_autosave(save, saved, live, joined, self.session_saves.keeps_autosave()) {
            crate::save::clear_autosave(&self.world_name);
        }
        let size_parts = self.session_saves.size_parts;
        let size_notice = self.session_saves.size_notice.filter(|notice| {
            matches!(notice, crate::save_headroom::Notice::Near { .. })
                && (saved || cfg!(target_arch = "wasm32") && save == SaveChoice::Abandon)
        });
        self.session_saves = SessionSaves::default();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.gameplay_preparation = None;
            self.gameplay_preparation_generation = self.gameplay_preparation_generation.wrapping_add(1);
        }
        // Nothing queued by the session being left may fire later into an
        // unrelated lobby visit (callers that hop re-queue AFTER this).
        self.pending_menu_action = None;
        self.pending_scenario_launch = None;
        self.relaunch_seats = None;
        // The island visit ends with its world; a trial's way back to the
        // island ends with any leave but the island's own hop (which sets it
        // again after this) and "Back to Trials" (which reads it before).
        self.island = None;
        self.island_return = None;
        self.pending_workshop_for_skin = false;
        self.region_broadcast_queue.clear();
        // Tier 3 S1 (T §11.2, "Lifetime"): the Hearth window and the refused-break note go with the
        // world (a joined client's own view state goes with its connection, dropped below).
        // The edge toasts and Satoshi's Place lines (T §11.4) end with the world too.
        self.place_edges.clear();
        for seat in &mut self.players {
            // Tier 3 S8g (S8g-1 diff review, major 4) — the hang ends with the world:
            // the retained seat keeps no rope and no pending press.
            seat.let_go_grapple();
            seat.struck_hostile_tick = None;
            seat.hearth_return = None;
            seat.last_hearth_return_tick = None;
            seat.death_kept_at_hearth = None;
        }
        self.standing_show.clear();
        for p in &mut self.players {
            p.open_hearth = None;
            p.hearth_break_tried = None;
            p.hearth_welcome = crate::hearth_ui::WelcomeState::default();
        }
        // Spec 40 — the wardrobe is a GLOBAL asset, flushed whatever happened
        // to the world (the debounce may not have fired yet).
        if self.wardrobe_dirty {
            self.wardrobe_dirty = false;
            self.wardrobe_save_counter = 0;
            crate::wardrobe_store::save(self.world.player_wardrobe.set());
        }

        // Network teardown, both targets (a browser joiner holds a
        // `remote_client` too). Tell the server we are going so it can free the
        // slot, then drop: dropping the HostedServer closes the accept thread
        // and the announce socket.
        if let Some(mut client) = self.remote_client.take()
            && client.is_connected()
        {
            client.disconnect();
        }
        self.hosted_server = None;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.lan_host = None;
            self.entry_toast.discard();
        }
        // Online play by contact §5.1 step 6 — give the router its port back,
        // close the relay REQs, retire the bearer.
        #[cfg(not(target_arch = "wasm32"))]
        self.stop_online();
        // Everything that writes this world is gone: another copy of the game may open it.
        #[cfg(not(target_arch = "wasm32"))]
        { self.world_session = Default::default(); }
        self.remote_items.clear();
        self.remote_projectiles.clear();
        self.remote_mobs.clear();
        self.remote_mobs_clock = None;
        self.own_health.reset();
        self.joiner_actions.clear();
        // Tier 3 S6b-1 fix round (B4-B9 review): a joined Plan copy's records end with the connection.
        #[cfg(not(target_arch = "wasm32"))]
        self.plan_takes.end_connection();
        // Tier 3 S6b-2 (Agent 2b2a): and so do its joined build records (unapplied; the host's copy is the truth).
        #[cfg(not(target_arch = "wasm32"))]
        self.plan_builds_client.end_connection();
        self.sent_uses.clear();
        self.remote_players.clear();
        self.remote_swing.clear();
        self.pending_block_changes.clear();
        self.pending_mined.clear();
        // C3a-fix-1 — window-event carriers held while edits were unsent
        // belong to the session being left: applied to a later session they
        // would land stale items and push its fresh `events_applied` to this
        // one's numbers.
        self.window_inbox.clear();

        // Session overlays that belong to the world being left.
        self.play_timing.route = Default::default();
        self.scenario = None;
        self.scenario_fresh_arena = false;
        self.trial_end = Default::default();
        self.active_trial = None;
        self.trial_outcome = None;
        self.challenge_board_open = false;
        self.controls_card_open = false;
        self.build_guide = None;

        if exit_dead_ends(to, crate::showcase::should_dead_end_exit(&self.showcase)) {
            // Showcase: Quit is a one-step dead-end to the terminal exit
            // screen, never back to the lobby (spec §10).
            self.showcase_exited = true;
        } else {
            let mut menu = crate::menu::MenuState::new();
            // A handover this leave cancelled is said in the lobby, where it
            // is drawn (a toast set in the world never reaches it).
            menu.notice = handover_notice.or_else(|| size_notice.map(|n| n.message_with(size_parts)));
            self.mode = crate::GameMode::Menu(Box::new(menu));
        }
        after(self);
        true
    }

    /// The window's close button (native — the browser has no close-save; its
    /// autosave rides IndexedDB). Closing is one more way out of a world, so it
    /// goes through `leave_world` like Save & Quit, and SAVES while the player
    /// is in a loaded world this machine owns — their own or a Trial arena
    /// (never from the lobby, mid-load, after "Quit without saving", or a joined
    /// session). A close-save that FAILS keeps the window open in the world, the
    /// toast saying why (review 2026-10-06), to retry, "Quit without saving", or
    /// close again — which tries the save once more and quits either way,
    /// keeping the autosave if it fails again ([`after_close_save`]). Returns
    /// whether the app should exit.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn close_window(&mut self) -> bool {
        let in_world = matches!(self.mode, crate::GameMode::Playing | crate::GameMode::Paused { .. });
        let choice = close_choice(in_world, self.live_world);
        let left = self.live_world.is_none() || self.leave_world(choice, ExitTo::Quit);
        match after_close_save(left, self.session_saves.close_save_failed) {
            CloseOutcome::Quit => true,
            CloseOutcome::StayToRetry => {
                self.session_saves.close_save_failed = true;
                let hint = close_again_hint(self.kept_autosave_age().as_deref());
                if let Some((msg, _)) = self.toast.as_mut() {
                    msg.push_str(&hint);
                }
                false
            }
            CloseOutcome::QuitKeepingAutosave => {
                // Never saves, never clears the autosave, always leaves.
                self.leave_world(SaveChoice::Abandon, ExitTo::Quit);
                true
            }
        }
    }

    /// CP12 (CP10 review MEDIUM-1): the ONE exit function. Every way out of
    /// the process comes here: the window's close button, the lobby's Quit,
    /// Esc in the lobby and the updater's Restart (the lobby's two as
    /// `MenuAction`s; the event loop then exits after the frame). Online
    /// hosting is let go first (bounded, on this thread), then the world is
    /// closed as the close button always did ([`Self::close_window`]: a
    /// failed close-save keeps the window, returns false and runs no grace).
    /// Only once the close went through, so after `leave_world`'s last-chance
    /// hand-off of a retired publication, a handover Committed still being
    /// published gets at most [`EXIT_GRACE`] before the process ends; a
    /// recipient's wait for Committed never holds the exit (it resumes at
    /// the next start either way).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn exit_app(&mut self) -> bool {
        #[cfg(test)]
        {
            self.exit_calls += 1;
        }
        self.stop_online_on_exit();
        if !self.close_window() {
            return false;
        }
        // Guardian copy workers run during handover's grace. Give them
        // only the remaining budget, with a shorter cap of their own.
        let started = std::time::Instant::now();
        crate::handover::live::resumer::Resumer::global().finish_within(EXIT_GRACE);
        self.guardian_copy.finish_within(EXIT_GRACE.saturating_sub(started.elapsed()));
        true
    }

    /// Leave a world whose session ended under the player (host quit or
    /// crashed, the connection dropped, a kick), then say why in the lobby.
    pub(crate) fn leave_world_with_notice(&mut self, save: SaveChoice, notice: String) {
        self.leave_world(save, ExitTo::Lobby);
        if let crate::GameMode::Menu(menu) = &mut self.mode {
            menu.notice = Some(notice);
        }
    }

    /// Start a scenario picked from inside a world (J board, `/scenario`).
    /// Returns true if the player stays in this world (overlay or refusal),
    /// false if they left for the arena.
    pub(crate) fn launch_scenario_from_world(&mut self, def: ScenarioDef) -> bool {
        // D3 — network exposure: a solo-hosted world launches like single-player.
        let networked = self.networked();
        match challenge_launch_mode(&def, networked) {
            LaunchMode::InWorld => {
                self.start_scenario(def);
                true
            }
            LaunchMode::Arena => !self.hop_to_arena(def, None),
            LaunchMode::Refused => {
                self.toast = Some((
                    ARENA_ONLINE_REFUSAL.to_string(),
                    web_time::Instant::now() + std::time::Duration::from_secs(5),
                ));
                true
            }
        }
    }

    /// Leave this arena for a fresh run of `def` (a Trial's "Try again", or
    /// its end card's "Next" with the next trial's `token`), launched exactly
    /// as the gallery's Play launches it. A trial launched from the island
    /// keeps its way back across the hop: "Back to Trials" from the new run
    /// still lands at the island, at the new trial's doorway. Returns false if
    /// the player stayed (a save that failed, told why).
    pub(crate) fn relaunch_in_fresh_arena(&mut self, def: ScenarioDef, token: Option<&str>) -> bool {
        let ret = self
            .island_return
            .clone()
            .filter(|r| self.world_name.starts_with(&r.trial_folder))
            .map(|r| match token {
                Some(t) => crate::trials_island_flow::IslandReturn {
                    token: t.to_string(),
                    trial_folder: crate::trials_island_flow::trial_folder(&def),
                },
                None => r,
            });
        self.hop_to_arena(def, ret)
    }

    /// Leave first (saving; it cancels anything already queued), then queue
    /// the launch: the lobby's first frame fires it exactly as if the Trials
    /// gallery's Play had been clicked. A save that failed keeps the player
    /// here, told why: no hop, and `false`.
    fn hop_to_arena(&mut self, def: ScenarioDef, island_return: Option<crate::trials_island_flow::IslandReturn>) -> bool {
        let seats = crate::local_join::RelaunchSeats { p1_gamepad: self.p1_gamepad, seats: self.players.len() };
        self.leave_then(SaveChoice::Save, ExitTo::Lobby, move |game| {
            game.relaunch_seats = Some(seats);
            game.pending_menu_action = Some((
                crate::menu::MenuAction::PlayScenario { def: Box::new(def) },
                web_time::Instant::now(),
            ));
            // `leave_world` forgot the island; a relaunch remembers it again.
            game.island_return = island_return;
            game.release_cursor();
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::{named_builtin_def, KitItem, ScenarioKind};

    #[test]
    fn close_saves_only_a_live_local_world_in_play() {
        // Lobby / splash / first Loading frame / after Quit-without-saving:
        // nothing is live, so nothing is written (no phantom "default").
        assert!(!should_save_on_close(false, None));
        assert!(!should_save_on_close(true, None));
        // A live own world, in play or paused over it.
        assert!(should_save_on_close(true, Some(WorldKind::Local)));
        // Back on the menu after leaving: the kind was taken on leave, but even
        // a stale one must not save outside the world.
        assert!(!should_save_on_close(false, Some(WorldKind::Local)));
        // Never a joined session.
        assert!(!should_save_on_close(true, Some(WorldKind::Joined)));
    }

    #[test]
    fn closing_inside_an_arena_saves_the_run_and_keeps_its_crash_copy_until_saved() {
        // Review W3 B1: closing mid-Satori-Rush discarded the run AND deleted
        // its 5-minute crash-recovery copy.
        assert!(should_save_on_close(true, Some(WorldKind::Arena)));
        assert_eq!(close_choice(true, Some(WorldKind::Arena)), SaveChoice::Save);
        assert_eq!(close_choice(true, Some(WorldKind::Local)), SaveChoice::Save);
        // A save that failed leaves the crash copy for recovery.
        assert!(!should_clear_autosave(SaveChoice::Save, false, Some(WorldKind::Arena), false, false));
        // A landed save supersedes it (left beside the fresh save, a stale
        // autosave could roll it back).
        assert!(should_clear_autosave(SaveChoice::Save, true, Some(WorldKind::Arena), false, false));
    }

    #[test]
    fn a_close_never_clears_an_autosave_it_did_not_supersede() {
        for live in [None, Some(WorldKind::Local), Some(WorldKind::Arena), Some(WorldKind::Joined)] {
            for in_world in [false, true] {
                let choice = close_choice(in_world, live);
                assert_ne!(choice, SaveChoice::Discard, "a close is never a discard");
                for (joined, keep) in [(false, false), (true, false), (false, true), (true, true)] {
                    // Whatever happens, an unsaved close never clears it.
                    assert!(!should_clear_autosave(choice, false, live, joined, keep));
                }
            }
        }
        // Only the player's explicit "Quit without saving" discards it.
        assert!(should_clear_autosave(SaveChoice::Discard, false, Some(WorldKind::Local), false, false));
        assert!(should_clear_autosave(SaveChoice::Discard, false, Some(WorldKind::Arena), false, false));
        // A joined session has none of its own to clear.
        assert!(!should_clear_autosave(SaveChoice::Discard, false, Some(WorldKind::Joined), true, false));
    }

    /// Review 2026-10-06 — a save that keeps failing left "Quit without saving"
    /// (a Discard) as the only way out, and a Discard deleted the autosave: the
    /// whole session lost, where a failed Save & Quit on main kept it. After a
    /// failed save, or in a session opened FROM the autosave (with a damaged
    /// world.dat, the only good copy), a Discard keeps it.
    #[test]
    fn a_discard_keeps_the_autosave_after_a_failed_save_or_an_autosave_open() {
        let local = Some(WorldKind::Local);
        for (save_failed, opened_from_autosave, keeps) in [
            (false, false, false),
            (true, false, true),
            (false, true, true),
            (true, true, true),
        ] {
            let s = SessionSaves { save_failed, opened_from_autosave, close_save_failed: false, ..SessionSaves::default() };
            assert_eq!(s.keeps_autosave(), keeps, "{s:?}");
            assert_eq!(
                should_clear_autosave(SaveChoice::Discard, false, local, false, s.keeps_autosave()),
                !keeps,
                "{s:?}"
            );
            // A save that landed still supersedes it, whatever came before.
            assert!(should_clear_autosave(SaveChoice::Save, true, local, false, s.keeps_autosave()));
        }
    }

    #[test]
    fn session_saves_follow_the_saves_that_land_and_fail() {
        assert_eq!(SessionSaves::opened(false), SessionSaves::default());
        let mut s = SessionSaves::opened(true);
        assert!(s.keeps_autosave(), "opened from the autosave");
        s.note_save(false);
        assert!(s.save_failed && s.keeps_autosave());
        s.close_save_failed = true;
        // A save that lands writes world.dat and drops the autosave: nothing
        // left to guard, and the next close saves again.
        s.note_save(true);
        assert_eq!(s, SessionSaves::default());
        s.note_save(false);
        assert!(s.keeps_autosave(), "a later failure guards it again");
    }

    /// A close whose save failed keeps the player in the world (to retry). The
    /// SECOND close tries the save once more and quits either way — keeping the
    /// autosave when it fails again — so a save that keeps failing never traps
    /// the player. Third review (2026-10-06): the flag used to make EVERY later
    /// close quit without even trying to save, however much was played since.
    #[test]
    fn a_second_close_retries_the_save_once_then_quits_keeping_the_autosave() {
        for live in [Some(WorldKind::Local), Some(WorldKind::Arena)] {
            // Every close of a live own world saves — after a failed one too.
            assert_eq!(close_choice(true, live), SaveChoice::Save);
            assert!(should_save_on_leave(close_choice(true, live), live, false));
        }
        // The save landed (or there was nothing to save): quit.
        assert_eq!(after_close_save(true, false), CloseOutcome::Quit);
        assert_eq!(after_close_save(true, true), CloseOutcome::Quit);
        // The first failure stays in the world, to retry.
        assert_eq!(after_close_save(false, false), CloseOutcome::StayToRetry);
        // The retry failed too: quit anyway, by a close that keeps the autosave.
        assert_eq!(after_close_save(false, true), CloseOutcome::QuitKeepingAutosave);
        for live in [Some(WorldKind::Local), Some(WorldKind::Arena)] {
            assert!(!should_save_on_leave(SaveChoice::Abandon, live, false), "no third try");
            assert!(!should_clear_autosave(SaveChoice::Abandon, false, live, false, true), "kept");
        }
        // Any save that lands clears the flag: the next close is a first close.
        let mut s = SessionSaves { close_save_failed: true, save_failed: true, ..SessionSaves::default() };
        s.note_save(true);
        assert!(!s.close_save_failed);
        assert_eq!(after_close_save(false, s.close_save_failed), CloseOutcome::StayToRetry);
    }

    #[test]
    fn quit_without_saving_says_when_it_keeps_the_autosave() {
        assert_eq!(quit_no_save_label(None), "Quit Without Saving");
        assert_eq!(
            quit_no_save_label(Some("3 minutes ago")),
            "Quit — your autosave from 3 minutes ago is kept"
        );
        assert_eq!(quit_no_save_warning(None), "Unsaved progress will be lost!");
        assert_eq!(
            quit_no_save_warning(Some("3 minutes ago")),
            "Anything since your autosave from 3 minutes ago will be lost."
        );
        assert_eq!(
            close_again_hint(Some("just now")),
            " Close the window again to try once more and quit — if the save fails again, \
             your autosave from just now is kept."
        );
        assert_eq!(
            close_again_hint(None),
            " Close the window again to try once more and quit — if the save fails again, \
             the game quits without saving."
        );
    }

    #[test]
    fn only_a_quit_dead_ends_a_showcase_kiosk() {
        // Review W3 S4: the J-board arena hop and the end cards dead-ended
        // the kiosk on the terminal exit screen.
        assert!(exit_dead_ends(ExitTo::Quit, true));
        assert!(!exit_dead_ends(ExitTo::Lobby, true));
        assert!(!exit_dead_ends(ExitTo::Quit, false));
        assert!(!exit_dead_ends(ExitTo::Lobby, false));
    }

    #[test]
    fn a_queued_arena_launch_never_fires_into_a_later_lobby_visit() {
        // Review W3 S6.
        use std::time::Duration;
        let t0 = Duration::ZERO;
        assert_eq!(queued_launch_step(false, true, t0), QueuedLaunch::Fire);
        assert_eq!(queued_launch_step(true, true, t0), QueuedLaunch::Supersede);
        assert_eq!(queued_launch_step(true, false, t0), QueuedLaunch::Supersede);
        assert_eq!(queued_launch_step(false, false, t0), QueuedLaunch::Wait);
        assert_eq!(
            queued_launch_step(false, false, QUEUED_LAUNCH_TIMEOUT),
            QueuedLaunch::TimedOut
        );
    }

    #[test]
    fn a_joiner_cannot_switch_to_creative_from_the_pause_menu() {
        // Review W3 S1.
        assert!(creative_switch_locked(false, true, false));
        assert!(creative_switch_locked(true, false, false));
        assert!(!creative_switch_locked(false, false, false));
        // A player here dead: Respawn first.
        assert!(creative_switch_locked(false, false, true));
    }

    #[test]
    fn a_joiner_cannot_teleport_itself() {
        // Its body is the server's (Spec 04 §5.3.1); in its own world, it can.
        assert!(!self_teleport_allowed(true));
        assert!(self_teleport_allowed(false));
        assert!(JOINED_TELEPORT_REFUSED.contains("joined someone else's world"));
    }

    #[test]
    fn leave_never_saves_a_joined_session_or_a_discard() {
        use SaveChoice::*;
        assert!(should_save_on_leave(Save, Some(WorldKind::Local), false));
        assert!(should_save_on_leave(Save, Some(WorldKind::Arena), false));
        assert!(!should_save_on_leave(Save, Some(WorldKind::Joined), true));
        // A join that never finished loading has no kind yet, but is joined.
        assert!(!should_save_on_leave(Save, None, true));
        assert!(!should_save_on_leave(Discard, Some(WorldKind::Local), false));
        assert!(!should_save_on_leave(Save, None, false));
    }

    #[test]
    fn classify_prefers_joined_over_arena() {
        assert_eq!(classify_world(true, true), WorldKind::Joined);
        assert_eq!(classify_world(false, true), WorldKind::Arena);
        assert_eq!(classify_world(false, false), WorldKind::Local);
    }

    #[test]
    fn scavenger_from_the_board_goes_to_its_arena_not_the_current_world() {
        // Audit P3: Scavenger (Timed Challenge) cleared the real inventory.
        let def = named_builtin_def("scavenger").expect("scavenger is bundled");
        assert_eq!(challenge_launch_mode(&def, false), LaunchMode::Arena);
    }

    #[test]
    fn kit_challenge_never_grants_its_kit_in_the_current_world() {
        // Audit P7: a kit Challenge in-world was an infinite item tap.
        let mut def = named_builtin_def("scavenger").unwrap();
        def.objective = crate::scenario::Objective::FreeRoam;
        def.kind = ScenarioKind::Challenge;
        def.arena = None;
        def.kit = vec![KitItem { name: "stone".to_string(), count: 64 }];
        assert_eq!(challenge_launch_mode(&def, false), LaunchMode::Arena);
        // No kit, no clear → may overlay the current world.
        def.kit.clear();
        assert_eq!(challenge_launch_mode(&def, false), LaunchMode::InWorld);
        // An arena launch is refused inside a multiplayer session; an overlay
        // is still fine.
        def.kit = vec![KitItem { name: "stone".to_string(), count: 64 }];
        assert_eq!(challenge_launch_mode(&def, true), LaunchMode::Refused);
        def.kit.clear();
        assert_eq!(challenge_launch_mode(&def, true), LaunchMode::InWorld);
    }

    #[test]
    fn every_bundled_challenge_routes_to_an_arena() {
        for (name, _) in crate::scenario::challenge_listing() {
            let def = named_builtin_def(name).unwrap();
            let needs = def.arena.is_some()
                || !def.kit.is_empty()
                || crate::scenario::provision_clears_inventory(&def);
            let mode = challenge_launch_mode(&def, false);
            assert_eq!(mode == LaunchMode::Arena, needs, "{name}: launch mode {mode:?} disagrees with its definition");
            assert!(needs, "{name}: every bundled trial plays on something of its own");
        }
    }

    /// Review 2026-12-19 #1: the kit-free trials that ride, fly or craft on
    /// their arena used to start in place from the J board and `/scenario`,
    /// with no horse, no blimp and no crafting table, and on a joined client.
    #[test]
    fn a_kit_free_trial_with_an_arena_never_starts_in_place() {
        for token in ["ride", "up-and-away", "craft"] {
            let def = named_builtin_def(token).unwrap();
            assert!(def.kit.is_empty() && !crate::scenario::provision_touches_inventory(&def), "{token} has no kit");
            assert!(def.arena.is_some(), "{token} has an arena");
            assert_eq!(challenge_launch_mode(&def, false), LaunchMode::Arena, "{token} goes to its arena");
            assert_eq!(challenge_launch_mode(&def, true), LaunchMode::Refused, "{token} is refused online and when joined");
        }
        // A kit-free def with no arena still overlays, online or not.
        let mut bare = named_builtin_def("ride").unwrap();
        bare.arena = None;
        assert_eq!(challenge_launch_mode(&bare, false), LaunchMode::InWorld);
        assert_eq!(challenge_launch_mode(&bare, true), LaunchMode::InWorld);
    }

    /// Review 2026-12-19 #3: Raiders at the Gate, won in an arena opened to
    /// the network, then "Try again": it used to restart in place with the
    /// kit handed out again and the raiders still dead. Now it is refused, and
    /// only a bare overlay restarts in place.
    #[test]
    fn a_networked_arena_retry_is_refused_not_restarted_in_place() {
        let kill = named_builtin_def("kill").unwrap();
        assert_eq!(retry_mode(&kill, true, true), RetryMode::Refused);
        assert_eq!(retry_mode(&kill, true, false), RetryMode::FreshArena);
        // An arena trial that somehow runs as an overlay still never restarts in place.
        assert_eq!(retry_mode(&kill, false, true), RetryMode::Refused);
        assert_eq!(retry_mode(&kill, false, false), RetryMode::FreshArena);
        let hearth = named_builtin_def("first-hearth").unwrap();
        assert_eq!(retry_mode(&hearth, true, true), RetryMode::Refused);
        // A bare overlay (no arena, no kit, no clear) restarts in place, online or not.
        let mut bare = named_builtin_def("ride").unwrap();
        bare.arena = None;
        assert_eq!(retry_mode(&bare, false, true), RetryMode::InPlace);
        assert_eq!(retry_mode(&bare, false, false), RetryMode::InPlace);
    }

    /// Review 2026-12-19 #8: a wipe that fails stops the launch before the new
    /// settings are written, and a settings write that fails stops it too.
    #[test]
    fn a_failed_wipe_or_meta_write_stops_the_launch() {
        let mut wrote = false;
        let r = prepare_fresh_arena(true, || Err("busy".to_string()), || {
            wrote = true;
            Ok(())
        });
        assert!(r.is_err_and(|e| e.contains("busy")));
        assert!(!wrote, "nothing written over an old arena that would not go");
        assert!(prepare_fresh_arena(false, || panic!("no wipe asked"), || Err("full".to_string())).is_err());
        assert!(prepare_fresh_arena(true, || Ok(()), || Err("full".to_string())).is_err());
        assert!(prepare_fresh_arena(true, || Ok(()), || Ok(())).is_ok());
        assert!(prepare_fresh_arena(false, || panic!("no wipe asked"), || Ok(())).is_ok());
    }

    #[test]
    fn joiner_commands_run_without_op() {
        assert_eq!(local_command_op_level(true), OpLevel::None);
        assert_eq!(local_command_op_level(false), OpLevel::Op);
    }

    #[test]
    fn joiner_cannot_give_or_gamemode_but_can_help() {
        let mut registry = crate::commands::CommandRegistry::new();
        crate::commands::builtins::register_all(&mut registry);
        let mut world = World::new();
        let mut players = vec![crate::player_slot::PlayerSlot::new(
            0,
            glam::Vec3::new(0.5, 80.0, 0.5),
            1.0,
        )];
        let (mut wt, mut step, mut creative) = (0u32, 1u32, false);
        let mut mode = crate::play_mode::PlayMode::Survival;
        let (mut c, mut e, mut p) = (false, false, false);
        let mut log = Vec::new();
        let mut ctx = crate::commands::CommandContext {
            world: &mut world,
            world_time: &mut wt,
            world_time_step: &mut step,
            is_creative: &mut creative,
            play_mode: &mut mode,
            seed: 1,
            world_name: "remote_game",
            players: &mut players,
            player_idx: 0,
            op_level: local_command_op_level(true),
            current_tick: 0,
            log: &mut log,
            registry: &registry,
            cheats_used_marker: &mut c,
            ever_creative_marker: &mut e,
            pure_survival_broken_marker: &mut p,
        };
        for cheat in [
            "/give diamond_block 64",
            "/gamemode creative",
            // The weather is the host's: a joiner gets what `/time set` gives it.
            "/weather clear",
            "/time set night",
            "/scenario scavenger",
            // Review W3 S2: a Race teleports + places beacons; a Challenge
            // can grant a kit. Both are refused to a joiner.
            "/trial sprint",
            "/trial scavenger",
            "/trial",
        ] {
            let r = crate::commands::dispatch(cheat, &mut ctx, &registry);
            assert!(
                matches!(r, crate::commands::CommandResult::Error(ref m) if m.starts_with("permission denied")),
                "{cheat} must be refused to a joiner, got {r:?}"
            );
        }
        let r = crate::commands::dispatch("/help", &mut ctx, &registry);
        assert!(!matches!(r, crate::commands::CommandResult::Error(_)), "/help got {r:?}");
        drop(ctx);
        assert!(!creative, "a refused /gamemode must not flip the mode");
        assert!(!c, "a refused /weather or /time must not mark the ledger");
        assert_eq!(players[0].inventory.distinct_item_kinds(), 0, "a refused /give must not grant");
    }

    #[test]
    fn a_failed_or_closed_connection_ends_the_joined_session() {
        use crate::remote_client::ConnectionState;
        assert_eq!(connection_end_reason(&ConnectionState::Connecting), None);
        assert_eq!(
            connection_end_reason(&ConnectionState::Connected { player_index: 1, seed: 7 }),
            None
        );
        assert_eq!(
            connection_end_reason(&ConnectionState::Failed("refused".into())).as_deref(),
            Some("refused")
        );
        assert!(connection_end_reason(&ConnectionState::Disconnected).is_some());
    }

    #[test]
    fn a_hosts_region_edit_reaches_the_server_world_and_its_broadcast() {
        // Audit P7: host-side `/we` never reached the server or joiners.
        use crate::block;
        let mut host = World::new();
        let mut server = World::new();
        server.set_block(0, 4, 0, block::BATTERY);
        server.insert_power_device(
            (0, 4, 0),
            crate::power::PowerDeviceData::new(
                crate::power::PowerDeviceKind::Battery,
                crate::meta::facing(0),
            ),
        );
        host.set_block(0, 4, 0, block::BATTERY);
        let mut changed = Vec::new();
        crate::worldedit::region_set(&mut host, [0, 4, 0], [1, 4, 0], block::STONE, &mut changed);
        let edits = region_broadcast(&host, &changed);
        assert_eq!(edits.len(), 2);
        for bc in &edits {
            server.apply_remote_block_change(bc);
        }
        assert_eq!(server.get_block(0, 4, 0), block::STONE);
        assert_eq!(server.get_block(1, 4, 0), block::STONE);
        assert!(server.power_device_at((0, 4, 0)).is_none(), "no ghost battery on the server");
    }

    #[test]
    fn split_screen_refused_while_networked() {
        assert!(split_screen_seat_allowed(false));
        assert!(!split_screen_seat_allowed(true));
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_failed_save_says_why_and_that_the_last_save_is_safe() {
        assert_eq!(
            save_failed_toast("refusing to write: existing world_meta.json is damaged"),
            "Couldn't save: refusing to write: existing world_meta.json is damaged. \
             The world is still open and your last save is safe. Try saving again."
        );
    }

    #[test]
    fn clear_per_world_fields_drops_the_last_worlds_state() {
        let mut w = World::new();
        w.block_meta.insert((1, 2, 3), 7);
        w.render_hidden.insert((1, 2, 3));
        w.salt_licks.insert((4, 5, 6));
        w.tapped_rubber_logs.insert((1, 1, 1), 99);
        w.waypoints.push(crate::waypoint::Waypoint {
            id: 1,
            name: "home".to_string(),
            pos: [0, 64, 0],
            colour: [255, 176, 0],
            kind: crate::waypoint::WaypointKind::Manual,
        });
        clear_per_world_fields(&mut w);
        assert!(w.block_meta.is_empty());
        assert!(w.render_hidden.is_empty());
        assert!(w.salt_licks.is_empty());
        assert!(w.tapped_rubber_logs.is_empty());
        assert!(w.waypoints.is_empty());
        assert!(w.exhibits.is_empty());
        assert!(w.rigs.is_empty());
    }
    /// Harness tests for `leave_world` itself (the real GameState, headless).
    /// GPU-gated like every `game_harness` test.
    #[cfg(not(target_arch = "wasm32"))]
    fn isolate_saves() {
        let tmp = std::env::temp_dir().join(format!("axenstax-harness-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        // SAFETY: every harness test sets the same pid-scoped value.
        unsafe { std::env::set_var("AXENSTAX_WORLDS_DIR", &tmp) };
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
    fn game_harness_leave_world_ends_the_joined_build_records() {
        isolate_saves();
        let mut hg = crate::test_game_harness::HeadlessGame::boot_into_world("exit-ends-builds");
        let mut inv = crate::inventory::Inventory::new();
        inv.add_item(crate::item::ItemStack::new_block(crate::block::STONE, 2));
        assert!(hg.state.plan_builds_client.sent(7, [0, 0, 0], vec![(crate::block::STONE, 1)], &mut inv, 1, 1, 0));
        assert_eq!(hg.state.plan_builds_client.len(), 1);
        hg.state.leave_world(SaveChoice::Discard, ExitTo::Lobby);
        assert_eq!(hg.state.plan_builds_client.len(), 0, "leaving ends every build record, unapplied");
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
    fn game_harness_leave_world_cancels_a_queued_arena_launch() {
        isolate_saves();
        let mut hg = crate::test_game_harness::HeadlessGame::boot_into_world("exit-cancels-queue");
        let def = named_builtin_def("scavenger").unwrap();
        hg.state.pending_menu_action = Some((
            crate::menu::MenuAction::PlayScenario { def: Box::new(def.clone()) },
            web_time::Instant::now(),
        ));
        hg.state.pending_scenario_launch = None;
        hg.state.leave_world(SaveChoice::Save, ExitTo::Lobby);
        assert!(hg.state.pending_menu_action.is_none(), "leave_world cancels a queued launch");
        assert!(hg.state.live_world.is_none());
        assert!(matches!(hg.state.mode, crate::GameMode::Menu(_)));
        assert!(crate::save::world_exists("exit-cancels-queue"), "Save wrote the world");
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
    fn game_harness_board_arena_hop_saves_then_queues_the_launch() {
        isolate_saves();
        let mut hg = crate::test_game_harness::HeadlessGame::boot_into_world("exit-board-hop");
        let def = named_builtin_def("scavenger").unwrap();
        assert!(!hg.state.launch_scenario_from_world(def), "left for the arena");
        assert!(crate::save::world_exists("exit-board-hop"), "saved before teardown");
        assert!(hg.state.live_world.is_none());
        assert!(hg.state.scenario.is_none(), "no kit/clear ran in the player's own world");
        assert!(
            matches!(hg.state.pending_menu_action, Some((crate::menu::MenuAction::PlayScenario { .. }, _))),
            "queued AFTER leave_world's cancel"
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
    fn game_harness_closing_an_arena_saves_it() {
        isolate_saves();
        let mut hg = crate::test_game_harness::HeadlessGame::boot_into_world("exit-arena-close");
        hg.state.live_world = Some(WorldKind::Arena);
        // The window-close path (main.rs `CloseRequested`).
        assert!(hg.state.close_window(), "the window closes");
        assert!(crate::save::world_exists("exit-arena-close"), "the arena run was saved");
    }

    /// A unique world name per harness test (they share one worlds dir).
    #[cfg(not(target_arch = "wasm32"))]
    fn harness_world(tag: &str) -> String {
        let name = format!("{tag}-{:?}", std::thread::current().id())
            .replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "-");
        let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
        name
    }

    /// Damage `name`'s meta so every save of it is refused (`meta_write_blocked`).
    #[cfg(not(target_arch = "wasm32"))]
    fn make_saves_fail(name: &str) {
        let dir = crate::save::world_dir(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("world_meta.json"), b"{ torn").unwrap();
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
    fn game_harness_early_save_refusals_protect_recovery_and_allow_retry() {
        use crate::progression::{GameplayBinding, WorldPlayer};

        let _root = crate::save::WorldsRootGuard::new("exit-early-refusals");
        let mut game = crate::test_game_harness::HeadlessGame::boot_into_world("valley");
        let state = &mut game.state;
        state.save_live_world().unwrap();
        state.players[0].player.pos.x += 1.0;
        state.autosave_live_world();
        state.finish_background_save();
        let recovery = crate::save::world_dir("valley").join("autosave/world.dat");
        let before = std::fs::read(&recovery).unwrap();
        assert_ne!(before, std::fs::read(crate::save::world_dir("valley").join("world.dat")).unwrap());
        let identity = state.local_personal.take();
        let other = if state.handover_signed_in() == Some([1; 32]) { [2; 32] } else { [1; 32] };
        state.local_personal = Some(GameplayBinding::WorldLocal {
            scope: [3; 16],
            player: WorldPlayer::Npub(other),
        });
        state.pause_save();
        assert!(state.toast.as_ref().unwrap().0.contains("Sign in as this world's saved player"));
        assert!(state.kept_autosave_age().is_some());
        assert_eq!(std::fs::read(&recovery).unwrap(), before);

        state.local_personal = identity;
        state.autosave_live_world();
        state.finish_background_save();
        assert!(state.kept_autosave_age().is_some(), "periodic success still needs protection");
        state.save_live_world().expect("retry with the original player");
        assert!(!state.session_saves.keeps_autosave());
        state.players[0].player.pos.x += 1.0;
        state.autosave_live_world();
        state.finish_background_save();
        let before = std::fs::read(&recovery).unwrap();
        state.world.quest_scope = None;
        state.ecs.spawn((crate::quest_npcs::QuestNpcId([7; 16]),));
        state.toast = None;
        state.autosave_live_world();
        assert!(state.toast.as_ref().unwrap().0.contains("Quest givers have no durable world scope"));
        assert!(state.session_saves.keeps_autosave());
        assert!(!state.leave_world(SaveChoice::Save, ExitTo::Quit));
        assert!(state.kept_autosave_age().is_some());
        assert!(state.leave_world(SaveChoice::Discard, ExitTo::Quit));
        assert_eq!(std::fs::read(&recovery).unwrap(), before);
    }

    /// Review 2026-10-06 — a failed Save & Quit used to only log, then leave:
    /// the session was lost in silence. Now the player stays in the world, told
    /// why, and the crash-recovery autosave is kept.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
    fn game_harness_a_failed_save_and_quit_keeps_the_player_in_the_world() {
        isolate_saves();
        let name = harness_world("exit-save-fails");
        let mut hg = crate::test_game_harness::HeadlessGame::boot_into_world(&name);
        let s = &hg.state;
        crate::save::autosave_world(&name, &s.world, &s.players, s.biome_gen.seed, &[], &[], None, None).unwrap();
        make_saves_fail(&name);

        hg.state.mode = crate::GameMode::Paused { confirm_quit: false, confirm_creative: false };
        assert!(!hg.state.leave_world(SaveChoice::Save, ExitTo::Quit), "a failed save never leaves");
        assert!(!matches!(hg.state.mode, crate::GameMode::Menu(_)), "still in the world");
        assert_eq!(hg.state.live_world, Some(WorldKind::Local), "still live: a retry can save it");
        let (toast, _) = hg.state.toast.clone().expect("the player is told");
        assert!(toast.starts_with("Couldn't save: "), "{toast}");
        assert!(toast.ends_with("Try saving again."), "{toast}");
        assert!(
            crate::save::world_dir(&name).join("autosave/world.dat").is_file(),
            "the crash-recovery autosave is kept"
        );
        // Every other exit that saves stays too: the J-board arena hop...
        let def = named_builtin_def("scavenger").unwrap();
        assert!(hg.state.launch_scenario_from_world(def), "the hop is refused, not taken");
        assert!(hg.state.pending_menu_action.is_none(), "no launch queued");
        // ...and the Trial / end-card exits.
        assert!(!hg.state.leave_world(SaveChoice::Save, ExitTo::Lobby));
        assert_eq!(hg.state.live_world, Some(WorldKind::Local));

        // "Quit without saving" still leaves — and, after the failed save, says
        // and does keep the autosave (review 2026-10-06).
        let age = hg.state.kept_autosave_age().expect("the autosave is kept");
        assert!(quit_no_save_label(Some(&age)).starts_with("Quit — your autosave from "));
        assert!(hg.state.leave_world(SaveChoice::Discard, ExitTo::Quit));
        assert!(hg.state.live_world.is_none());
        assert!(
            crate::save::world_dir(&name).join("autosave/world.dat").is_file(),
            "a discard after a failed save keeps the autosave"
        );
    }

    /// Third review (2026-10-06) — a failed window-close save keeps the player in
    /// the world; the next close tries the save once more and quits either way,
    /// keeping the autosave when that fails too. A save that lands in between
    /// makes the next close a first close again.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
    fn game_harness_a_second_close_retries_the_save_then_quits_keeping_the_autosave() {
        isolate_saves();
        let name = harness_world("exit-close-retry");
        let mut hg = crate::test_game_harness::HeadlessGame::boot_into_world(&name);
        let dir = crate::save::world_dir(&name);
        let autosave = |hg: &crate::test_game_harness::HeadlessGame| {
            let s = &hg.state;
            crate::save::autosave_world(&name, &s.world, &s.players, s.biome_gen.seed, &[], &[], None, None).unwrap();
        };
        autosave(&hg);
        let good_meta = std::fs::read(dir.join("world_meta.json")).ok();
        make_saves_fail(&name);

        assert!(!hg.state.close_window(), "a failed close stays in the world");
        let (toast, _) = hg.state.toast.clone().expect("the player is told");
        assert!(toast.contains("Close the window again to try once more and quit"), "{toast}");
        // A save that lands in between: the next close is a first close again.
        match &good_meta {
            Some(bytes) => std::fs::write(dir.join("world_meta.json"), bytes).unwrap(),
            None => std::fs::remove_file(dir.join("world_meta.json")).unwrap(),
        }
        hg.state.pause_save();
        assert!(!hg.state.session_saves.close_save_failed, "a landed save clears it");
        autosave(&hg);
        make_saves_fail(&name);
        assert!(!hg.state.close_window(), "a first close again: stays");
        // The second close retries, fails, and quits keeping the autosave.
        assert!(hg.state.close_window(), "the second close quits");
        assert!(hg.state.live_world.is_none());
        assert!(dir.join("autosave/world.dat").is_file(), "the autosave is kept");
    }

    /// Review 2026-10-06 — the pause menu's Save cleared the crash-recovery
    /// autosave even when the save failed. Now: cleared only once a save
    /// landed; a failure says why.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
    fn game_harness_pause_save_keeps_the_autosave_unless_the_save_landed() {
        isolate_saves();
        let name = harness_world("exit-pause-save");
        let mut hg = crate::test_game_harness::HeadlessGame::boot_into_world(&name);
        let dir = crate::save::world_dir(&name);
        let s = &hg.state;
        crate::save::autosave_world(&name, &s.world, &s.players, s.biome_gen.seed, &[], &[], None, None).unwrap();
        let good_meta = std::fs::read(dir.join("world_meta.json")).ok();
        make_saves_fail(&name);

        hg.state.toast = None;
        hg.state.pause_save();
        assert!(dir.join("autosave/world.dat").is_file(), "a failed save keeps the autosave");
        let (toast, _) = hg.state.toast.clone().expect("the player is told");
        assert!(toast.starts_with("Couldn't save: ") && toast.ends_with("Try saving again."));

        // Repaired: the save lands and supersedes the autosave.
        match good_meta {
            Some(bytes) => std::fs::write(dir.join("world_meta.json"), bytes).unwrap(),
            None => std::fs::remove_file(dir.join("world_meta.json")).unwrap(),
        }
        hg.state.toast = None;
        hg.state.pause_save();
        assert!(crate::save::world_exists(&name), "the save landed");
        assert!(!dir.join("autosave").exists(), "a landed save clears the autosave");
        assert!(hg.state.toast.is_none(), "no failure toast");
    }

    /// Review 2026-10-06 — opening a world from its crash-recovery autosave
    /// deleted that autosave straight away; with a damaged `world.dat` that was
    /// the only good copy. It is now kept until a save writes `world.dat`.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[ignore = "needs a GPU adapter holding the 506-layer atlas — run: cargo test -- --ignored game_harness"]
    fn game_harness_an_autosave_open_keeps_the_autosave_until_a_save_lands() {
        isolate_saves();
        let name = harness_world("exit-autosave-open");
        let dir = crate::save::world_dir(&name);
        let mut w = World::new();
        w.set_block(3, 64, 5, crate::block::BEDROCK);
        crate::save::write_world_folder(
            &name,
            &crate::save::WorldMeta::new(&name),
            &crate::save::minimal_world_save_for_tests(7),
            &w,
        )
        .unwrap();
        let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.5, 80.0, 0.5), 1.0);
        crate::save::autosave_world(&name, &w, std::slice::from_ref(&slot), 7, &[], &[], None, None).unwrap();
        // The last manual save is damaged (no footer, so the open isn't refused).
        std::fs::write(dir.join("world.dat"), b"\x01not a world save").unwrap();

        let mut hg = crate::test_game_harness::HeadlessGame::boot_into_world(&name);
        assert_eq!(hg.state.world.get_block(3, 64, 5), crate::block::BEDROCK, "opened from the autosave");
        assert!(dir.join("autosave/world.dat").is_file(), "the only good copy is kept");

        // A save that lands writes world.dat, and only then is the autosave dropped.
        assert!(hg.state.leave_world(SaveChoice::Save, ExitTo::Lobby));
        assert!(!dir.join("autosave").exists());
        let mut back = World::new();
        crate::save::load_world(&name, &mut back).expect("world.dat is good again");
        assert_eq!(back.get_block(3, 64, 5), crate::block::BEDROCK);
    }
}
