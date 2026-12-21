//! Shared four-tick machine rules. Outcomes are already applied to the world;
//! the bounded local batch carries policy and presentation facts, never items.
use crate::{block, block_machines::MachineCtx, protocol::BlockChange, world::World};
use glam::Vec3;

pub type Cell = (i32, i32, i32);
pub const MAX_MACHINE_FACTS: usize = 128;
pub const MAX_MACHINE_BYTES: usize = 16 * 1024;
const MAX_VISUALS: usize = 8;
const BUILD_NAME_BYTES: usize = 128;

#[derive(Clone, Copy, Debug, Default)]
pub struct LocalMachineState {
    pub positions: [Option<Vec3>; 4],
    pub chests: [Option<Cell>; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct MachineRules {
    pub raining: bool,
    pub seed: u32,
    pub can_detonate: bool,
    pub mode: crate::play_mode::PlayMode,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MachineFact {
    FurnaceCompleted(Cell),
    PistonUsed,
    /// Damage was calculated against each blast's settled world. The client
    /// applies these hits in order through its existing armour/i-frame rules.
    Keg {
        pos: Cell,
        hits: [f32; 4],
        close_chests: u8,
        detonated: bool,
    },
}

/// Committed trial outcomes of one machine phase, counted apart from the
/// facts so a full fact batch never loses one: a finished Plan cannot finish
/// again, and a beat's output is already in its chest. Each count saturates
/// (far beyond any trial's need); only a batch that delivers locally counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrialOutcomes {
    /// Plan auto-builds completed (not a Great Work's stage): `ChallengeEvent::PlanBuilt`.
    pub plans_built: u16,
    /// Item outputs per Works machine, `[Sawmill, Stone Mill, Bloomery]`:
    /// `ChallengeEvent::WorksOutput`.
    pub works: [u16; 3],
}

impl TrialOutcomes {
    fn works_slot(kind: u8) -> Option<usize> {
        use crate::scenario::WorksMachine;
        WorksMachine::from_kind(kind).map(|m| match m {
            WorksMachine::Sawmill => 0,
            WorksMachine::StoneMill => 1,
            WorksMachine::Bloomery => 2,
        })
    }

    /// The Works output count for a record kind (0 for a kind that makes no item).
    #[cfg(test)]
    pub fn works_of(&self, kind: u8) -> u16 {
        Self::works_slot(kind).map_or(0, |i| self.works[i])
    }

    /// The trial events these outcomes fire, one per counted outcome: Plans
    /// built, then each Works machine's outputs (Sawmill, Stone Mill, Bloomery).
    pub fn events(&self) -> impl Iterator<Item = crate::scenario::ChallengeEvent> {
        use crate::scenario::{ChallengeEvent, WorksMachine};
        let works = [WorksMachine::Sawmill, WorksMachine::StoneMill, WorksMachine::Bloomery];
        std::iter::repeat_n(ChallengeEvent::PlanBuilt, usize::from(self.plans_built)).chain(
            works
                .into_iter()
                .zip(self.works)
                .flat_map(|(kind, n)| std::iter::repeat_n(ChallengeEvent::WorksOutput { kind }, usize::from(n))),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ejection {
    pub pos: Cell,
    pub spawn: Vec3,
    pub dir: Vec3,
    pub effect: crate::dispenser::EjectEffect,
}

/// Tier 3 S7 (T §8) — a crew's beat that stamped at least one new cell: the build's anchor and the last cell
/// that beat placed. Presentation only (dust and hammer motes on a local client); never items or authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrewVisual {
    pub anchor: Cell,
    pub cell: Cell,
}

/// A committed machine beat at its source. This bounded local presentation
/// stream is independent of gameplay facts and never defers simulation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeatSound {
    Piston,
    Rack,
    Cooked,
    Works(u8),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MachineBatch {
    deliver_local: bool,
    facts: Vec<MachineFact>,
    pub ejections: Vec<Ejection>,
    pub saplings: Vec<Cell>,
    /// Tier 3 S7 — at most `MAX_VISUALS` crew beats, local delivery only; full means later ones are dropped.
    pub crew_visuals: Vec<CrewVisual>,
    pub beat_sounds: Vec<(Cell, BeatSound)>,
    pub rack_ready: bool,
    pub building_completed: bool,
    pub build_name: String,
    /// Committed trial outcomes, delivered apart from `facts` (local only).
    trial: TrialOutcomes,
}

impl MachineBatch {
    pub fn reserve(deliver_local: bool) -> Option<Self> {
        let mut batch = Self {
            deliver_local,
            ..Self::default()
        };
        if deliver_local {
            batch.facts.try_reserve_exact(MAX_MACHINE_FACTS).ok()?;
            batch.ejections.try_reserve_exact(MAX_VISUALS).ok()?;
            batch.saplings.try_reserve_exact(MAX_VISUALS).ok()?;
            batch.crew_visuals.try_reserve_exact(MAX_VISUALS).ok()?;
            batch.beat_sounds.try_reserve_exact(MAX_VISUALS).ok()?;
            batch.build_name.try_reserve_exact(BUILD_NAME_BYTES).ok()?;
        }
        (batch.owned_bytes() <= MAX_MACHINE_BYTES).then_some(batch)
    }

    pub fn owned_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.facts.capacity() * std::mem::size_of::<MachineFact>()
            + self.ejections.capacity() * std::mem::size_of::<Ejection>()
            + self.saplings.capacity() * std::mem::size_of::<Cell>()
            + self.crew_visuals.capacity() * std::mem::size_of::<CrewVisual>()
            + self.beat_sounds.capacity() * std::mem::size_of::<(Cell, BeatSound)>()
            + self.build_name.capacity()
    }

    pub fn facts(&self) -> &[MachineFact] {
        &self.facts
    }
    pub fn trial_outcomes(&self) -> TrialOutcomes {
        self.trial
    }
    fn room(&self) -> bool {
        !self.deliver_local || self.facts.len() < MAX_MACHINE_FACTS
    }
    fn remaining(&self) -> usize {
        if self.deliver_local {
            MAX_MACHINE_FACTS - self.facts.len()
        } else {
            usize::MAX
        }
    }
    fn record(&mut self, fact: MachineFact) {
        if self.deliver_local {
            assert!(self.room(), "reserve machine delivery before mutation");
            self.facts.push(fact);
        }
    }
    fn sound(&mut self, pos: Cell, kind: BeatSound) {
        if self.deliver_local && self.beat_sounds.len() < MAX_VISUALS {
            self.beat_sounds.push((pos, kind));
        }
    }
    /// A Plan auto-build completed: counted for the local client, whatever
    /// the facts hold.
    fn plan_built(&mut self) {
        if self.deliver_local {
            self.trial.plans_built = self.trial.plans_built.saturating_add(1);
        }
    }
    /// A Works machine of record kind `kind` committed a beat's item.
    fn works_output(&mut self, kind: u8) {
        if self.deliver_local
            && let Some(i) = TrialOutcomes::works_slot(kind)
        {
            self.trial.works[i] = self.trial.works[i].saturating_add(1);
        }
    }
    /// Tier 3 S7 — note a crew's beat for the local client, when there is room. Never waits on room:
    /// stamping and settlement have already happened.
    fn crew_beat(&mut self, anchor: Cell, cell: Cell) {
        if self.deliver_local && self.crew_visuals.len() < MAX_VISUALS {
            self.crew_visuals.push(CrewVisual { anchor, cell });
        }
    }
    fn build_finished(&mut self, name: &str) {
        if !self.deliver_local {
            return;
        }
        self.building_completed = true;
        self.build_name.clear();
        for ch in name.chars() {
            if self.build_name.len() + ch.len_utf8() > BUILD_NAME_BYTES {
                break;
            }
            self.build_name.push(ch);
        }
    }
}

/// One machine phase, in the established growth→eject→piston→workstation→
/// campfire→furnace→composter→keg→rack→manual-construction order. The caller
/// owns the cadence. `on_blast` lands remote damage at each blast boundary;
/// local effects retain that order in the reserved batch.
pub fn step(
    ctx: &mut MachineCtx<'_>,
    rules: MachineRules,
    locals: &LocalMachineState,
    batch: &mut MachineBatch,
    changes: &mut Vec<BlockChange>,
    mut on_blast: impl FnMut(&World, Cell),
) {
    crate::bee_hive::accumulate_honey(ctx.world, ctx.ecs, ctx.tick);
    let blight = crate::blight::allowed(rules.mode, ctx.world);
    let growth = crate::growth::tick_growth(ctx.world, ctx.tick, rules.raining, rules.seed, blight);
    changes.extend(growth.crop_changes);
    for &cell in &growth.grown_cells {
        if batch.deliver_local
            && batch.saplings.len() < MAX_VISUALS
            && block::is_any_log_block(ctx.world.get_block(cell.0, cell.1, cell.2))
        {
            batch.saplings.push(cell);
        }
    }
    changes.extend(crate::block_machines::cell_changes(
        ctx.world,
        &growth.grown_cells,
    ));

    for order in crate::dispenser::tick_dispensers(ctx.world) {
        let pos = order.pos;
        let out = crate::dispenser::realise_order(ctx, order);
        if batch.deliver_local && batch.ejections.len() < MAX_VISUALS {
            batch.ejections.push(Ejection {
                pos,
                spawn: out.spawn,
                dir: out.dir,
                effect: out.effect,
            });
        }
        changes.extend(out.changes);
    }
    if batch.room() {
        let cells = crate::piston::tick_pistons(ctx.world);
        if let Some(&cell) = cells.first() {
            batch.sound(cell, BeatSound::Piston);
            batch.record(MachineFact::PistonUsed);
        }
        changes.extend(crate::block_machines::cell_changes(ctx.world, &cells));
    }

    if ctx
        .tick
        .is_multiple_of(crate::villager::CLAIM_SCAN_INTERVAL as u64)
    {
        crate::villager::release_orphan_claims(ctx.ecs, ctx.world);
        crate::villager::tick_workstation_claims(ctx.ecs, ctx.world);
        crate::villager::tick_gossip_refresh(ctx.ecs, ctx.tick);
        crate::villager::tick_raid_warning_gossip(ctx.ecs, ctx.world);
    }
    tick_campfires(ctx, batch, changes);
    // Living world Tier 2 S6 — a Commons Shelf's fill and looted byte follow its
    // contents, whoever (a seat, a joiner's window, a hopper) changed them.
    crate::shelf::tick(ctx.world, crate::shelf::day_of_tick(ctx.tick), changes);

    // Tick determinism (Spec 01 §4.1.4): a full batch defers the furnaces
    // after it, so they are visited in position order, not hash order.
    let mut furnaces: Vec<_> = ctx.world.iter_furnaces().map(|(p, _)| p).collect();
    furnaces.sort_unstable();
    for pos in furnaces {
        // If this furnace could finish, its policy fact must fit before even
        // its fuel/input changes. A full batch defers the remaining furnaces.
        if !batch.room() {
            break;
        }
        if crate::furnace::tick_at(ctx.world, pos, changes)
            .is_some_and(|out| out.recipe_completed.is_some())
        {
            batch.record(MachineFact::FurnaceCompleted(pos));
        }
    }
    crate::composter::tick_all(ctx.world);

    // Tier 3 S2 (T §7.5) — the kegs whose fuse ran out, in cell order (the sweep walks an
    // unordered map). Every one's lighter row is taken now, whether or not it then goes off, and
    // before any of them does, so a chain from one cannot hand its lighter to another; the kegs of
    // this batch are marked so no blast primes them again. A keg held back by a full batch keeps
    // its row (the sweep did not return it).
    let mut due = crate::power::tick_keg_fuses_bounded(ctx.world, batch.remaining());
    due.sort_unstable();
    let lighters: Vec<Option<crate::authorship::AuthorKey>> = due.iter().map(|&p| ctx.world.take_lighter(p)).collect();
    ctx.world.places.due_kegs.extend(due.iter().copied());
    for (pos, by) in due.into_iter().zip(lighters) {
        let mut hits = [0.0; 4];
        let mut close_chests = 0;
        if rules.can_detonate {
            let blast = crate::explosion::detonate_keg_core(
                ctx.world,
                ctx.ecs,
                ctx.water,
                ctx.lava,
                ctx.registry,
                pos,
                by.as_ref(),
            );
            for (slot, body) in locals.positions.iter().enumerate() {
                if let Some(body) = body {
                    let centre = (pos.0 as f32 + 0.5, pos.1 as f32 + 0.5, pos.2 as f32 + 0.5);
                    let at = (body.x, body.y, body.z);
                    let los = crate::explosion::line_of_sight_factor(centre, at, |x, y, z| {
                        ctx.registry.is_solid(ctx.world.get_block(x, y, z))
                    });
                    hits[slot] = crate::explosion::blast_damage(
                        centre,
                        at,
                        crate::explosion::BLAST_RADIUS,
                        crate::explosion::KEG_BLAST_DAMAGE,
                        los,
                    );
                }
                if locals.chests[slot]
                    .is_some_and(|chest| blast.destroyed.iter().any(|&(cell, _)| cell == chest))
                {
                    close_chests |= 1 << slot;
                }
            }
            changes.extend(blast.changes);
            on_blast(ctx.world, pos);
        }
        batch.record(MachineFact::Keg {
            pos,
            hits,
            close_chests,
            detonated: rules.can_detonate,
        });
    }
    ctx.world.places.due_kegs.clear();

    let racks: Vec<_> = ctx.world.drying_racks.keys().copied().collect();
    for pos in racks {
        if !ctx.world.is_column_present_at(pos.0, pos.2) {
            continue;
        }
        let operating = crate::drying_rack::is_operating(ctx.world, pos.0, pos.1, pos.2);
        if let Some(data) = ctx.world.drying_racks.get_mut(&pos) {
            let out = crate::drying_rack::tick_one(data, operating);
            if !out.newly_mature_slots.is_empty() {
                batch.rack_ready |= batch.deliver_local;
                batch.sound(pos, BeatSound::Rack);
            }
        }
    }
    // Tier 3 S3 (T §5) — the Works blocks' cycle: a machine in every world, whatever its pace, in
    // loaded chunks only, in record (cell) order, never in the Places step.
    crate::places::mill::tick_reporting(ctx.world, ctx.tick, changes, |kind, cell| {
        batch.works_output(kind);
        batch.sound(cell, BeatSound::Works(kind));
    });
    tick_construction(ctx.world, ctx.ecs, batch, changes);
}

fn tick_campfires(ctx: &mut MachineCtx<'_>, batch: &mut MachineBatch, changes: &mut Vec<BlockChange>) {
    // Tick determinism (Spec 01 §4.1.4): position order pins the order of the
    // block changes this emits. It doesn't reach simulated state: a pillar
    // stops at the first non-smoke cell, so one fire's flip and clear never
    // touch what another fire reads.
    let mut positions: Vec<_> = ctx.world.iter_campfires().map(|(p, _)| p).collect();
    positions.sort_unstable();
    for pos in positions {
        if !ctx.world.is_column_present_at(pos.0, pos.2) {
            continue;
        }
        let current = ctx.world.get_block(pos.0, pos.1, pos.2);
        let Some(data) = ctx.world.campfire_at_mut(pos) else {
            continue;
        };
        let finishing = current == block::CAMPFIRE && data.fuel_ticks > 0
            && data.slots.iter().any(|slot| slot.item.is_some()
                && slot.progress_ticks == crate::campfire::COOK_TICKS_PER_ITEM - 1);
        let out = crate::campfire::tick_one(data, current);
        if finishing {
            batch.sound(pos, BeatSound::Cooked);
        }
        if let Some(block) = out.block_change {
            ctx.world.set_block(pos.0, pos.1, pos.2, block);
            crate::lighting::update_for_block_change(ctx.world, pos, current, block, ctx.registry);
            changes.push(crate::game_loop::broadcast_change(
                ctx.world, pos.0, pos.1, pos.2, block,
            ));
        }
        let smoke = match out.smoke_state {
            crate::campfire::SmokeState::On => {
                crate::campfire::place_smoke_pillar(ctx.world, pos.0, pos.1, pos.2)
            }
            crate::campfire::SmokeState::Off => {
                crate::campfire::clear_smoke_pillar(ctx.world, pos.0, pos.1, pos.2)
            }
            crate::campfire::SmokeState::NoChange => Vec::new(),
        };
        changes.extend(crate::block_machines::cell_changes(ctx.world, &smoke));
    }
}

fn tick_construction(
    world: &mut World,
    ecs: &mut hecs::World,
    batch: &mut MachineBatch,
    changes: &mut Vec<BlockChange>,
) {
    // Tier 3 S9-4 — a Great Work anchor that ended with no bag (its stone broken in the first stage, a restore that
    // dropped its Work) spills its lock at the anchor here, on every path, before anything is stamped.
    crate::works::build::drain_spills(world, ecs);
    // The 2026-12 security review: a site the restore set aside puts its paid materials down at its anchor.
    crate::plan::drain_site_spills(world, ecs);
    // Tier 3 S9-4 (M20) — in a `--no-lend` process the Works sleep, and neither world copy stamps a Work stage.
    let no_lend = crate::hosted_server::is_no_lend();
    let mut anchors: Vec<_> = world
        .construction_anchors
        .iter()
        // A commission's every-tick lifecycle is its only owner. Its refund,
        // online-player and status policy stays outside the generic sweep.
        .filter(|&(&pos, data)| {
            data.builder_credit.is_none()
                && construction_loaded(world, data)
                && !(no_lend && crate::works::build::is_work_anchor(world, pos))
        })
        .map(|(&pos, _)| pos)
        .collect();
    // The anchors live in a hash map: stamp them in cell order, so two Plans that land on the same
    // tick never let hash order decide which of them takes a seen set's last slot (T §7.2).
    anchors.sort_unstable();
    for anchor in anchors {
        let step = crate::plan::tick_build_reporting(world, anchor);
        // Tier 3 S7 (T §8) — a crew's beat that stamped a new cell shows, before any completion below.
        if step.crew
            && let Some(&(x, y, z, _)) = step.placed.last()
        {
            batch.crew_beat(anchor, (x, y, z));
        }
        for (x, y, z, block) in step.placed {
            changes.push(crate::game_loop::broadcast_change(world, x, y, z, block));
        }
        // What the stamps took off the cells they replaced (a laid Plan, wallpaper) is spilled there, once.
        crate::plan::spill_recovered(ecs, step.recovered);
        if crate::plan::build_is_complete(world, anchor) {
            if let Some(data) = world.construction_anchors.get(&anchor) {
                batch.build_finished(&data.plan.name);
            }
            // A Great Work's stage ends through the same call, but it is not a Plan build.
            let plan_build = !crate::works::build::is_work_anchor(world, anchor);
            if let Some(done) = crate::plan::complete_build(world, anchor) {
                if plan_build {
                    batch.plan_built();
                }
                // A Plan that skipped a claim cell hands its item back as a
                // ground stack, on every path (the same world the build ran in).
                crate::plan::spill_leftovers(ecs, anchor, done.leftovers);
                crate::plan::spill_recovered(ecs, done.recovered);
                if let Some(pos) = done.plaque {
                    changes.push(crate::game_loop::broadcast_change(
                        world,
                        pos.0,
                        pos.1,
                        pos.2,
                        block::ARCHITECT_PLAQUE,
                    ));
                }
            }
        }
    }
}

fn construction_loaded(world: &World, data: &crate::plan::ConstructionAnchorData) -> bool {
    let (x, y, z) = data.anchor;
    if data.plan.width == 0
        || data.plan.depth == 0
        || data.plan.height == 0
        || data.plan.cells.iter().any(|cell| {
            cell.rx >= data.plan.width || cell.ry >= data.plan.height || cell.rz >= data.plan.depth
        })
    {
        return false;
    }
    let (width, depth) = if data.rotations.is_multiple_of(2) {
        (data.plan.width, data.plan.depth)
    } else {
        (data.plan.depth, data.plan.width)
    };
    let present = |dx: i32, dy: i32, dz: i32| {
        let Some(tx) = x.checked_add(dx) else {
            return false;
        };
        let Some(tz) = z.checked_add(dz) else {
            return false;
        };
        let Some(ty) = y
            .checked_add(1)
            .and_then(|base| base.checked_add(dy))
        else {
            return false;
        };
        (0..=(crate::world::MAX_CHUNK_Y + 1) * crate::chunk::CHUNK_SIZE as i32 - 1).contains(&ty)
            && world.is_column_present_at(tx, tz)
    };
    // Include actual targets and the final plaque before pace/material writes.
    // Side tables survive eviction; get_block alone is not a presence test.
    world.is_column_present_at(x, z)
        && present(i32::from(width / 2), 0, i32::from(depth / 2))
        && crate::plan::rotate_cells(
            &data.plan.cells,
            data.rotations,
            data.plan.width,
            data.plan.depth,
        )
        .iter()
        .all(|cell| {
            let at = [i32::from(cell.rx), i32::from(cell.ry), i32::from(cell.rz)];
            // A door's top half or a bed's head is stamped with its first cell (`plan_meta::companion`).
            present(at[0], at[1], at[2])
                && crate::plan_meta::companion(cell.block_id, at, cell.meta).is_none_or(|(c, _)| present(c[0], c[1], c[2]))
        })
}

#[cfg(test)]
#[path = "sim_machine_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "sim_machine_trial_tests.rs"]
mod trial_tests;
