//! Local feedback for visible state transitions. Use the existing Copperline
//! clicks, chimes and warning as a small, consistent vocabulary. Gameplay
//! determines the outcome, never the cue.
use super::Cue;
use crate::audio::Sound;
use crate::scenario::Objective;
use web_time::{Duration, Instant};

pub(crate) const TRIAL_START: Cue =
    Cue::new("checkpoint", Sound::GemPickup, "Trial starts").scaled(0.43, 0.88);
pub(crate) const RACE_START: Cue =
    Cue::new("checkpoint", Sound::GemPickup, "Race starts").scaled(0.64, 1.18);
pub(crate) const TRIAL_UNLOCKED: Cue =
    Cue::new("find", Sound::GemPickup, "New Trial unlocked").scaled(0.44, 1.1);
pub(crate) const TRIAL_FINISH: Cue = Cue::new("win", Sound::GemPickup, "Trial complete");
pub(crate) const TIME_WARNING: Cue =
    Cue::new("checkpoint", Sound::Place, "Ten seconds left").scaled(0.48, 0.75);
pub(crate) const TIME_UP: Cue =
    Cue::new("confirm", Sound::GemPickup, "Time is up").scaled(0.59, 0.83);
pub(crate) const QUEST_COMPLETE: Cue =
    Cue::new("win", Sound::GemPickup, "Quest complete").scaled(0.67, 1.05);
pub(crate) const BOUNTY_CLAIMED: Cue =
    Cue::new("win", Sound::GemPickup, "Bounty claimed").scaled(0.57, 0.95);
pub(crate) const BUILD_COMPLETE: Cue =
    Cue::new("win", Sound::GemPickup, "Build complete").scaled(0.62, 1.0);
pub(crate) const COMMISSION_COMPLETE: Cue =
    Cue::new("win", Sound::GemPickup, "Commission complete").scaled(0.62, 0.9);
pub(crate) const RAID_START: Cue = Cue::new("fail", Sound::Break, "Raid begins").scaled(0.69, 0.8);
pub(crate) const RAID_CLEARED: Cue =
    Cue::new("win", Sound::GemPickup, "Raid cleared").scaled(0.78, 0.94);
pub(crate) const RAID_FAILED: Cue =
    Cue::new("fail", Sound::Break, "Raid failed").scaled(0.52, 0.88);
pub(crate) const RAID_CALLED_OFF: Cue =
    Cue::new("confirm", Sound::Place, "Raid called off").scaled(0.35, 0.85);
pub(crate) const COUCH_JOINED: Cue =
    Cue::new("confirm", Sound::GemPickup, "Local player joined").scaled(0.37, 1.1);
pub(crate) const WORLD_JOINED: Cue =
    Cue::new("confirm", Sound::GemPickup, "World joined").scaled(0.42, 0.88);
pub(crate) const CONNECTION_ENDED: Cue =
    Cue::new("fail", Sound::Break, "Connection ended").scaled(0.35, 0.94);
pub(crate) const CONTROLLER_LOST: Cue =
    Cue::new("fail", Sound::Break, "Controller disconnected").scaled(0.42, 1.1);
pub(crate) const SAVE_OK: Cue =
    Cue::new("confirm", Sound::GemPickup, "World saved").scaled(0.3, 1.08);
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const SAVE_FAILED: Cue =
    Cue::new("fail", Sound::Break, "Save failed").scaled(0.47, 0.89);
const PEER_JOINED: Cue = Cue::new("confirm", Sound::Place, "Player joined").scaled(0.24, 1.17);
const PEER_LEFT: Cue = Cue::new("ui", Sound::Place, "Player left").scaled(0.24, 0.76);
#[cfg(not(target_arch = "wasm32"))]
const CHAT_MESSAGE: Cue = Cue::new("ui", Sound::Place, "Chat message").scaled(0.15, 1.1);

/// Presentation-only rate guard for the public-to-this-screen player count
/// and already-permitted chat lines. A first snapshot just sets the baseline.
/// No peer identifiers, text, or new network traffic are needed.
#[derive(Default)]
pub(crate) struct EventSounds {
    peer_count: Option<usize>,
    peer_notice: Option<Instant>,
    #[cfg(not(target_arch = "wasm32"))]
    chat_notice: Option<Instant>,
}

impl EventSounds {
    pub(crate) fn peers(&mut self, count: usize, playing: bool, now: Instant) -> Option<Cue> {
        let before = self.peer_count.replace(count)?;
        if !playing
            || before == count
            || self
                .peer_notice
                .is_some_and(|last| now.duration_since(last) < Duration::from_secs(2))
        {
            return None;
        }
        self.peer_notice = Some(now);
        Some(if count > before {
            PEER_JOINED
        } else {
            PEER_LEFT
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn chat(&mut self, now: Instant) -> Option<Cue> {
        if self
            .chat_notice
            .is_some_and(|last| now.duration_since(last) < Duration::from_secs(3))
        {
            return None;
        }
        self.chat_notice = Some(now);
        Some(CHAT_MESSAGE)
    }
}

/// A live clock reports one warning as it crosses ten seconds. Never emit a
/// warning for an untimed objective, or one whose clock started at/below it.
/// Ending has priority over a crossed warning on the same tick.
pub(crate) fn timed_cue(
    objective: &Objective,
    before: u32,
    after: u32,
    ended: bool,
) -> Option<Cue> {
    let Objective::Timed { ticks } = objective else {
        return None;
    };
    if ended && before < *ticks && after >= *ticks {
        return Some(TIME_UP);
    }
    let warning = ticks.saturating_sub(10 * 20);
    if before < warning && after >= warning && after < *ticks {
        return Some(TIME_WARNING);
    }
    None
}

/// The same finish signal for all courses. Reserve the brighter, stronger
/// chime for a recorded personal best. Practice never has a record cue.
pub(crate) fn race_finish(canonical: bool, improved: bool, had_prev: bool) -> Cue {
    if canonical && improved {
        let words = if had_prev {
            "New personal best"
        } else {
            "First recorded finish"
        };
        Cue::new("win", Sound::GemPickup, words).scaled(0.85, 1.1)
    } else {
        Cue::WIN.scaled(0.68, 0.97)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timed_events_are_single_edges_with_no_warning_after_the_finish() {
        let timed = Objective::Timed { ticks: 600 };
        assert!(timed_cue(&timed, 398, 399, false).is_none());
        assert_eq!(
            timed_cue(&timed, 399, 400, false).unwrap().words,
            "Ten seconds left"
        );
        assert!(timed_cue(&timed, 400, 401, false).is_none());
        assert_eq!(
            timed_cue(&timed, 399, 600, true).unwrap().words,
            "Time is up"
        );
        assert!(timed_cue(&timed, 600, 600, true).is_none());
        assert!(timed_cue(&Objective::FreeRoam, 399, 400, false).is_none());
        assert!(timed_cue(&Objective::Timed { ticks: 100 }, 0, 1, false).is_none());
    }

    #[test]
    fn finishing_practice_never_sounds_like_a_record() {
        assert_eq!(race_finish(false, true, true).words, "Finish chime");
        assert_eq!(race_finish(true, false, true).words, "Finish chime");
        assert_eq!(
            race_finish(true, true, false).words,
            "First recorded finish"
        );
        assert_eq!(race_finish(true, true, true).words, "New personal best");
    }

    #[test]
    fn initial_peer_count_and_passive_snapshots_stay_quiet() {
        let now = Instant::now();
        let mut sounds = EventSounds::default();
        assert!(sounds.peers(3, false, now).is_none());
        assert!(sounds.peers(3, true, now).is_none());
        assert_eq!(sounds.peers(4, true, now).unwrap().words, "Player joined");
        assert!(
            sounds
                .peers(3, true, now + Duration::from_millis(150))
                .is_none()
        );
        // The suppressed change was still observed. No delayed sound.
        let later = now + Duration::from_secs(3);
        assert!(sounds.peers(3, true, later).is_none());
        assert_eq!(sounds.peers(2, true, later).unwrap().words, "Player left");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_burst_of_already_heard_chat_lines_gets_one_soft_notice() {
        let mut sounds = EventSounds::default();
        let now = Instant::now();
        assert!(sounds.chat(now).is_some());
        assert!(sounds.chat(now + Duration::from_secs(1)).is_none());
        assert!(sounds.chat(now + Duration::from_secs(3)).is_some());
    }
}
