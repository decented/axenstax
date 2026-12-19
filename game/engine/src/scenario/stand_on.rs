//! The "stand on this spot" event ([`ChallengeEvent::StandOn`]) and the hook
//! edge ([`ChallengeEvent::GrappleHook`]): the two trial events read off a
//! local seat's body each tick rather than fired by one gameplay action.
//!
//! `StandOn` is an ordinary event, so it works as an `Action` leaf inside a
//! `Sequence`, a `Checklist` or an `AnyOf` route. A trial marks its goal with a
//! block of its own (the purple amethyst in every bundled trial) and names that
//! block in the leaf.
//!
//! The rule (Trials audit §3.2):
//! - a seat is **over** a block when that block is in its feet cell or one or
//!   two cells below. A seated seat is judged at its mount's position, so a
//!   rider on a horse, a blimp resting on a pad and a cart on a rail above the
//!   marker all count;
//! - the event fires on **arrival**: when a seat comes to be over a target it
//!   was not over at the last look. Standing there fires nothing more;
//! - only the targets of **open** leaves are looked for (the current step of a
//!   `Sequence`, every unfinished `Checklist` item, every route of an `AnyOf`).
//!   With none open the world is never read. A leaf that opens while a seat is
//!   already over its block (standing, riding or carted there) does not count
//!   that seat: it must leave and come back;
//! - the event keeps **which seat** arrived and what it is riding then
//!   (`mounted`), so a riding trial (`"mounted": "Steed"`, `"Cart"` or
//!   `"Blimp"` on the leaf) counts only the seat that rode there: a seat that
//!   gets off and walks, or a second seat on foot, does not finish it.

use super::{ChallengeEvent, Mount, Objective, ScenarioState};
use crate::block::BlockId;
use crate::objective_progress::{first_incomplete_step, route_spans};

/// How many cells below the feet cell still count as "over" (a cart sits in
/// the rail's cell, so the marker under the rail is one below).
pub(crate) const REACH_BELOW: i32 = 2;

/// Which `(seat, block)` pairs were over an open target at the last look.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StandOnTrack {
    over: Vec<(usize, BlockId)>,
    /// The targets at the last look, so a target that has only just opened can
    /// be told from one that has been open a while.
    armed: Vec<BlockId>,
}

/// The blocks the open `StandOn` leaves of `obj` are waiting for, given this
/// objective's own `progress` slice. Duplicates are removed.
pub(crate) fn open_targets(obj: &Objective, progress: &[u32]) -> Vec<BlockId> {
    let mut out = Vec::new();
    walk(obj, progress, &mut out);
    out.sort_unstable();
    out.dedup();
    out
}

fn leaf_target(o: &Objective, done: u32) -> Option<BlockId> {
    match o {
        Objective::Action { event: ChallengeEvent::StandOn { block: Some(id), .. }, count } if done < *count => Some(*id),
        _ => None,
    }
}

fn walk(obj: &Objective, progress: &[u32], out: &mut Vec<BlockId>) {
    let get = |i: usize| progress.get(i).copied().unwrap_or(0);
    match obj {
        Objective::Action { .. } => out.extend(leaf_target(obj, get(0))),
        Objective::Sequence { steps } => {
            if let Some(i) = first_incomplete_step(steps, progress) {
                out.extend(leaf_target(&steps[i], get(i)));
            }
        }
        Objective::Checklist { items } => {
            out.extend(items.iter().enumerate().filter_map(|(i, o)| leaf_target(o, get(i))));
        }
        Objective::AnyOf { routes } => {
            for (route, (start, len)) in routes.iter().zip(route_spans(obj)) {
                if let Some(slice) = progress.get(start..start + len) {
                    walk(&route.objective, slice, out);
                }
            }
        }
        Objective::Place { .. } | Objective::Timed { .. } | Objective::FirstSatori | Objective::FreeRoam => {}
    }
}

/// The three cells a seat at `foot` stands over: its feet cell and the two
/// below, top first.
pub(crate) fn column_under(foot: glam::Vec3, block_at: &mut impl FnMut(i32, i32, i32) -> BlockId) -> [BlockId; 3] {
    let c = foot.floor().as_ivec3();
    [0, 1, REACH_BELOW].map(|d| block_at(c.x, c.y - d, c.z))
}

impl StandOnTrack {
    /// One look: `targets` are the open leaves' blocks, `seats` each live local
    /// seat's index and the position it is judged at. Answers `(seat, block)`
    /// for each seat that has just arrived over a block. With no target the
    /// world is never read (`block_at` is not called) and the record is cleared.
    pub(crate) fn look(
        &mut self,
        targets: &[BlockId],
        seats: &[(usize, glam::Vec3)],
        mut block_at: impl FnMut(i32, i32, i32) -> BlockId,
    ) -> Vec<(usize, BlockId)> {
        if targets.is_empty() {
            self.over.clear();
            self.armed.clear();
            return Vec::new();
        }
        let mut now = Vec::new();
        for &(seat, foot) in seats {
            let column = column_under(foot, &mut block_at);
            now.extend(targets.iter().filter(|t| column.contains(*t)).map(|t| (seat, *t)));
        }
        // A seat already over a target that has only just opened is noted, not
        // counted: it must leave and come back.
        let armed = std::mem::take(&mut self.armed);
        let arrived = now
            .iter()
            .filter(|p| !self.over.contains(p) && armed.contains(&p.1))
            .copied()
            .collect();
        self.over = now;
        self.armed = targets.to_vec();
        arrived
    }
}

impl ScenarioState {
    /// The blocks this run's open `StandOn` leaves wait for (empty once ended).
    pub(crate) fn stand_on_targets(&self) -> Vec<BlockId> {
        if self.ended {
            return Vec::new();
        }
        open_targets(&self.def.objective, &self.progress)
    }

    /// Look at the seats (see [`StandOnTrack::look`]; each with what it is
    /// riding) and answer one `StandOn` event per arrival, carrying the
    /// arriving seat's own mount, for the caller to fire.
    pub(crate) fn look_for_stand_on(
        &mut self,
        seats: &[(usize, glam::Vec3, Option<Mount>)],
        block_at: impl FnMut(i32, i32, i32) -> BlockId,
    ) -> Vec<ChallengeEvent> {
        let targets = self.stand_on_targets();
        let at: Vec<(usize, glam::Vec3)> = seats.iter().map(|&(i, pos, _)| (i, pos)).collect();
        self.stand_on
            .look(&targets, &at, block_at)
            .into_iter()
            .map(|(seat, id)| ChallengeEvent::StandOn {
                block: Some(id),
                mounted: seats.iter().find(|s| s.0 == seat).and_then(|s| s.2),
            })
            .collect()
    }
}

/// Did seat's hook take this step: a rope is out after the step, and either
/// none was out before it or the step fired afresh (a fire drops any rope and
/// hooks anew). A missed shot leaves no rope, so it answers `false`.
pub(crate) fn hook_took(rope_before: bool, fired: bool, rope_after: bool) -> bool {
    rope_after && (fired || !rope_before)
}

impl crate::GameState {
    /// Once a tick, after the mounts have moved and before a parked cart lets
    /// its rider off: fire `StandOn` for each local seat that has just come to
    /// be over an open leaf's block. Free when no `StandOn` leaf is open.
    pub(crate) fn observe_stand_on(&mut self) {
        let Some(scenario) = self.scenario.as_ref() else { return };
        if scenario.stand_on_targets().is_empty() {
            if let Some(s) = self.scenario.as_mut() {
                s.stand_on.over.clear();
                s.stand_on.armed.clear();
            }
            return;
        }
        let seats: Vec<(usize, glam::Vec3, Option<Mount>)> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.combat.dead)
            .map(|(i, p)| {
                let at = p
                    .riding
                    .and_then(|m| self.ecs.get::<&crate::entity::Position>(m).ok().map(|pos| pos.0))
                    .unwrap_or(p.player.pos);
                (i, at, p.riding.and_then(|m| Mount::of(&self.ecs, m)))
            })
            .collect();
        let world = &self.world;
        let events = match self.scenario.as_mut() {
            Some(s) => s.look_for_stand_on(&seats, |x, y, z| world.get_block(x, y, z)),
            None => Vec::new(),
        };
        for ev in events {
            self.fire_challenge(ev);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{AIR, AMETHYST_BLOCK, STONE};
    use glam::Vec3;

    fn ride_to(mounted: Mount) -> Objective {
        Objective::Action { event: ChallengeEvent::StandOn { block: Some(AMETHYST_BLOCK), mounted: Some(mounted) }, count: 1 }
    }

    fn stand_on(count: u32) -> Objective {
        Objective::Action { event: ChallengeEvent::StandOn { block: Some(AMETHYST_BLOCK), mounted: None }, count }
    }

    fn place(count: u32) -> Objective {
        Objective::Action { event: ChallengeEvent::PlaceBlock { block: None }, count }
    }

    fn def(objective: Objective) -> crate::scenario::ScenarioDef {
        crate::scenario::ScenarioDef {
            kind: crate::scenario::ScenarioKind::Challenge,
            display_name: "Fixture".to_string(),
            lock_creative: false,
            arena_mode: crate::scenario::ArenaMode::Reuse,
            kit: vec![],
            objective,
            scoring: crate::scenario::Scoring::None,
            arena_seed: None,
            tuning: crate::scenario::ScenarioTuning::default(),
            world_type: None,
            game_mode: None,
            time_lock: None,
            weather_lock: None,
            ground: None,
            water_depth: None,
            mobs_enabled: None,
            trial_race: None,
            card_art: None,
            unlock: None,
            arena: None,
        }
    }

    /// Amethyst at (5, 0, 0), stone floor at y = 0 elsewhere, air above.
    fn floor(x: i32, y: i32, _z: i32) -> BlockId {
        match (x, y) {
            (5, 0) => AMETHYST_BLOCK,
            (_, 0) => STONE,
            _ => AIR,
        }
    }

    /// Standing on top of the amethyst: feet at y = 1.
    const ON: Vec3 = Vec3::new(5.5, 1.0, 0.5);
    const OFF: Vec3 = Vec3::new(2.5, 1.0, 0.5);

    /// A track that has already looked once with nothing over the marker, so
    /// the next look is a real arrival.
    fn armed() -> StandOnTrack {
        let mut t = StandOnTrack::default();
        t.look(&[AMETHYST_BLOCK], &[(0, OFF)], floor);
        t
    }

    #[test]
    fn stand_on_fires_once_on_arrival_and_not_while_standing() {
        let mut t = StandOnTrack::default();
        let targets = [AMETHYST_BLOCK];
        assert!(t.look(&targets, &[(0, OFF)], floor).is_empty(), "not there yet");
        assert_eq!(t.look(&targets, &[(0, ON)], floor), vec![(0, AMETHYST_BLOCK)], "arrival fires");
        for _ in 0..40 {
            assert!(t.look(&targets, &[(0, ON)], floor).is_empty(), "standing there fires nothing more");
        }
        // A jump keeps the seat over it (the marker is still within two cells below).
        assert!(t.look(&targets, &[(0, ON + Vec3::Y * 1.2)], floor).is_empty());
        // Leaving and coming back is a second arrival.
        assert!(t.look(&targets, &[(0, OFF)], floor).is_empty());
        assert_eq!(t.look(&targets, &[(0, ON)], floor).len(), 1);
        // Each seat arrives for itself.
        assert_eq!(t.look(&targets, &[(0, ON), (1, ON)], floor).len(), 1, "seat 1 arrives, seat 0 stays");
    }

    #[test]
    fn stand_on_counts_a_cart_on_a_rail_and_a_rider() {
        let targets = [AMETHYST_BLOCK];
        // A cart stands in the rail cell on top of the marker: its position is
        // the rail cell plus the cart's small lift.
        let rail = |x: i32, y: i32, z: i32| if (x, y) == (5, 1) { crate::rail::TRACK } else { floor(x, y, z) };
        let cart = Vec3::new(5.5, 1.0 + crate::cart::CART_Y_OFFSET, 0.5);
        assert_eq!(armed().look(&targets, &[(0, cart)], rail), vec![(0, AMETHYST_BLOCK)]);
        // A mount (a horse, or a blimp come down on a pad) is judged at its own feet.
        assert_eq!(armed().look(&targets, &[(0, ON)], floor), vec![(0, AMETHYST_BLOCK)]);
        // A blimp hovering low over the pad still counts; one high above does not.
        assert_eq!(armed().look(&targets, &[(0, ON + Vec3::Y * 1.5)], floor).len(), 1);
        assert!(armed().look(&targets, &[(0, ON + Vec3::Y * 3.0)], floor).is_empty());
    }

    #[test]
    fn no_stand_on_check_runs_without_an_open_leaf() {
        let mut reads = 0;
        let mut t = StandOnTrack::default();
        let got = t.look(&[], &[(0, ON)], |x, y, z| {
            reads += 1;
            floor(x, y, z)
        });
        assert!(got.is_empty());
        assert_eq!(reads, 0, "no open leaf, so the world is never read");
        // A trial with no StandOn leaf has no targets at all.
        assert!(open_targets(&place(10), &[0]).is_empty());
    }

    #[test]
    fn only_open_leaves_are_looked_for() {
        let seq = Objective::Sequence { steps: vec![place(2), stand_on(1)] };
        assert!(open_targets(&seq, &[0, 0]).is_empty(), "the place step comes first");
        assert!(open_targets(&seq, &[1, 0]).is_empty());
        assert_eq!(open_targets(&seq, &[2, 0]), vec![AMETHYST_BLOCK], "now it is the current step");
        assert!(open_targets(&seq, &[2, 1]).is_empty(), "done");
        let list = Objective::Checklist { items: vec![stand_on(1), place(1)] };
        assert_eq!(open_targets(&list, &[0, 0]), vec![AMETHYST_BLOCK]);
        assert!(open_targets(&list, &[1, 0]).is_empty());
    }

    #[test]
    fn a_leaf_that_opens_with_the_seat_already_there_does_not_count_it() {
        let mut s = ScenarioState::new(def(Objective::Sequence { steps: vec![place(1), stand_on(1)] }));
        assert!(s.look_for_stand_on(&[(0, ON, None)], floor).is_empty(), "the place step is open, not this one");
        s.on_event(ChallengeEvent::PlaceBlock { block: Some(STONE) });
        assert!(s.look_for_stand_on(&[(0, ON, None)], floor).is_empty(), "already there when the leaf opened");
        assert!(s.look_for_stand_on(&[(0, ON, None)], floor).is_empty(), "still there");
        assert!(s.look_for_stand_on(&[(0, OFF, None)], floor).is_empty());
        let evs = s.look_for_stand_on(&[(0, ON, None)], floor);
        assert_eq!(evs, vec![ChallengeEvent::StandOn { block: Some(AMETHYST_BLOCK), mounted: None }], "leaving and coming back counts");
        for ev in evs {
            s.on_event(ev);
        }
        assert!(s.is_ended());
        assert!(s.stand_on_targets().is_empty(), "an ended run looks for nothing");
    }

    #[test]
    fn a_cart_put_on_the_marker_before_the_leaf_opens_does_not_finish_it() {
        // Rail Rider: the cart is put on the last rail and boarded while the
        // earlier step is still open; the ride itself must still happen.
        let rail = |x: i32, y: i32, z: i32| if (x, y) == (5, 1) { crate::rail::TRACK } else { floor(x, y, z) };
        let cart = Vec3::new(5.5, 1.0 + crate::cart::CART_Y_OFFSET, 0.5);
        let mut s = ScenarioState::new(def(Objective::Sequence { steps: vec![place(1), stand_on(1)] }));
        assert!(s.look_for_stand_on(&[(0, cart, None)], rail).is_empty());
        s.on_event(ChallengeEvent::PlaceBlock { block: Some(crate::rail::TRACK) });
        assert!(s.look_for_stand_on(&[(0, cart, None)], rail).is_empty(), "no ride, no finish");
        assert!(!s.is_ended());
        // The cart rolls away and comes back: now it is a ride.
        assert!(s.look_for_stand_on(&[(0, OFF, None)], rail).is_empty());
        assert_eq!(s.look_for_stand_on(&[(0, cart, None)], rail).len(), 1);
    }

    #[test]
    fn a_stand_on_pattern_matches_only_its_block() {
        let pat = ChallengeEvent::StandOn { block: Some(AMETHYST_BLOCK), mounted: None };
        assert!(pat.matches(&ChallengeEvent::StandOn { block: Some(AMETHYST_BLOCK), mounted: None }));
        assert!(!pat.matches(&ChallengeEvent::StandOn { block: Some(STONE), mounted: None }));
        assert!(!pat.matches(&ChallengeEvent::GrappleHook));
    }

    /// Saddle Up, Rail Rider and Up and Away: mount, then get off and walk to
    /// the marker. A riding leaf does not count the walk; it counts the ride.
    #[test]
    fn a_riding_leaf_counts_only_a_seat_that_rides_there() {
        for mount in [Mount::Steed, Mount::Cart, Mount::Blimp] {
            let mut s = ScenarioState::new(def(Objective::Sequence {
                steps: vec![Objective::Action { event: ChallengeEvent::RideEntity, count: 1 }, ride_to(mount)],
            }));
            s.on_event(ChallengeEvent::RideEntity);
            assert!(s.look_for_stand_on(&[(0, OFF, None)], floor).is_empty());
            for ev in s.look_for_stand_on(&[(0, ON, None)], floor) {
                s.on_event(ev);
            }
            assert!(!s.is_ended(), "{mount:?}: dismounted and walked there");
            assert!(s.look_for_stand_on(&[(0, OFF, Some(mount))], floor).is_empty());
            let wrong = if mount == Mount::Blimp { Mount::Steed } else { Mount::Blimp };
            for ev in s.look_for_stand_on(&[(0, ON, Some(wrong))], floor) {
                s.on_event(ev);
            }
            assert!(!s.is_ended(), "{mount:?}: arrived on the wrong mount");
            assert!(s.look_for_stand_on(&[(0, OFF, Some(mount))], floor).is_empty());
            for ev in s.look_for_stand_on(&[(0, ON, Some(mount))], floor) {
                s.on_event(ev);
            }
            assert!(s.is_ended(), "{mount:?}: rode there");
        }
    }

    /// Split-screen: seat 0 mounts while seat 1 walks to the marker. Only the
    /// seat that rides there counts.
    #[test]
    fn a_riding_leaf_ignores_another_seat_on_foot() {
        let mut s = ScenarioState::new(def(Objective::Sequence {
            steps: vec![Objective::Action { event: ChallengeEvent::RideEntity, count: 1 }, ride_to(Mount::Steed)],
        }));
        s.on_event(ChallengeEvent::RideEntity);
        assert!(s.look_for_stand_on(&[(0, OFF, Some(Mount::Steed)), (1, OFF, None)], floor).is_empty());
        let evs = s.look_for_stand_on(&[(0, OFF, Some(Mount::Steed)), (1, ON, None)], floor);
        assert_eq!(evs, vec![ChallengeEvent::StandOn { block: Some(AMETHYST_BLOCK), mounted: None }], "the event keeps seat 1's state");
        for ev in evs {
            s.on_event(ev);
        }
        assert!(!s.is_ended(), "seat 1 walked; seat 0 is the rider");
        for ev in s.look_for_stand_on(&[(0, ON, Some(Mount::Steed)), (1, ON, None)], floor) {
            s.on_event(ev);
        }
        assert!(s.is_ended(), "seat 0 rode there");
    }

    #[test]
    fn a_seat_s_mount_is_told_by_what_it_rides() {
        use crate::{entity::MobKind, mob::MobType};
        let mut ecs = hecs::World::new();
        let horse = ecs.spawn((MobKind(MobType::Horse),));
        let nostrich = ecs.spawn((MobKind(MobType::Nostrich),));
        let blimp = ecs.spawn((MobKind(MobType::Blimp),));
        let cart = ecs.spawn((crate::cart::CartData::default(),));
        let cow = ecs.spawn((MobKind(MobType::Cow),));
        assert_eq!(Mount::of(&ecs, horse), Some(Mount::Steed));
        assert_eq!(Mount::of(&ecs, nostrich), Some(Mount::Steed));
        assert_eq!(Mount::of(&ecs, blimp), Some(Mount::Blimp));
        assert_eq!(Mount::of(&ecs, cart), Some(Mount::Cart));
        assert_eq!(Mount::of(&ecs, cow), None);
    }

    #[test]
    fn a_mounted_stand_on_reads_and_writes_its_json() {
        let ev: ChallengeEvent = serde_json::from_str(r#"{"StandOn":{"block":73,"mounted":"Cart"}}"#).unwrap();
        assert_eq!(ev, ChallengeEvent::StandOn { block: Some(73), mounted: Some(Mount::Cart) });
        let plain: ChallengeEvent = serde_json::from_str(r#"{"StandOn":{"block":73}}"#).unwrap();
        assert_eq!(plain, ChallengeEvent::StandOn { block: Some(73), mounted: None });
        assert_eq!(serde_json::to_string(&plain).unwrap(), r#"{"StandOn":{"block":73}}"#, "an on-foot leaf writes as before");
    }

    #[test]
    fn a_hook_that_takes_fires_grapple_hook_once() {
        assert!(hook_took(false, true, true), "a fresh fire that takes");
        assert!(!hook_took(true, false, true), "hanging on the rope after is not another take");
        assert!(hook_took(true, true, true), "a fire while roped drops the rope and hooks anew");
        assert!(!hook_took(false, false, false));
    }

    #[test]
    fn a_missed_shot_fires_nothing() {
        assert!(!hook_took(false, true, false), "nothing in reach: no rope, no event");
        assert!(!hook_took(true, true, false), "a re-fire that misses drops the rope and takes nothing");
    }
}
