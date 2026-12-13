//! Tier 3 S8b P1 — the blimp, basics only (plan `s8b-lean-plan.md`, "P1").
//!
//! A blimp is a mob-shaped vehicle: `MobType::Blimp` with a [`BlimpData`], made by using a Blimp Envelope
//! on a block. It has no AI and no `Health`, so nothing damages or kills it, and it is never `Scattered`,
//! so it never despawns. It is `Flying` (no gravity): in P1 it sits where it was placed. Punching one that
//! nobody rides, that stands on something and that no rope holds turns it back into an Envelope item drop;
//! its gas is lost. A new blimp has no gas, so placing and punching can never be a free refill.
//!
//! P2 — riding: [`steer`] (from `riding::steer`) flies a ridden blimp where the look points, Space
//! climbs, Crouch descends, the wind nudges it, and it burns 1 gas a ridden tick; at or below
//! [`GAS_LOW`] it cannot climb and sinks gently until it stands on something. Crouch on the ground gets
//! the rider off. [`rest`] (the species pass, every path) holds an unridden blimp still and refills any
//! blimp standing within 3 blocks of a working Gas Works.

use glam::Vec3;

use crate::entity::{Flying, Hitbox, MobKind, OnGround, Position, Velocity};
use crate::item::{ItemStack, MaterialId};
use crate::mob::MobType;
use crate::world::World;

/// A full tank: one world day of riding (24,000 ridden ticks).
pub const GAS_FULL: u32 = 24_000;
/// At or below this (10%) a blimp cannot climb and sinks gently.
pub const GAS_LOW: u32 = 2_400;
/// The hull: 2 blocks wide, 3 tall.
pub const HULL_WIDTH: f32 = 2.0;
pub const HULL_HEIGHT: f32 = 3.0;
/// The highest foot cell a blimp may stand in (world top 256 less the hull).
pub const CEILING_FOOT_Y: i32 = 252;

/// Horizontal speed where the look points, b/tick (2 b/s).
pub const STEER_SPEED: f32 = 0.10;
/// Climb (Space) and descent (Crouch), b/tick.
pub const CLIMB_SPEED: f32 = 0.05;
/// The low-gas sink, b/tick: it comes down gently, never drops.
pub const LOW_SINK: f32 = 0.02;
/// The wind's nudge per unit of `wind::sample` speed, b/tick.
pub const WIND_NUDGE: f32 = 0.01;
/// Gas a grounded blimp takes a tick beside a working Gas Works (full in 1,200 ticks).
pub const REFILL_PER_TICK: u32 = 20;
/// How near (Chebyshev, blocks) the Gas Works must stand.
pub const REFILL_REACH: i32 = 3;
/// The one toast when the gas falls to [`GAS_LOW`].
pub const LOW_GAS_TOAST: &str = "Low on gas: it will come down gently.";
/// The line a rider sees on getting on.
pub const MOUNT_HINT: &str = "WASD to steer, Space up, Crouch down. Land to get off.";

/// A blimp's own state. `hooked` is a live fact (a grapple rope holds it), never saved; so is `wind`,
/// the nudge the authority's species pass found for it this tick ([`rest`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlimpData {
    pub gas: u32,
    pub hooked: bool,
    pub wind: Vec3,
}

/// The gas band a joiner reads off its mount's `EntityUpdate.state`: 0 at or below [`GAS_LOW`], then
/// 1..=4 by quarters of the rest of the tank.
pub fn gas_band(gas: u32) -> u8 {
    if gas <= GAS_LOW {
        return 0;
    }
    (1 + (gas - GAS_LOW - 1) * 4 / (GAS_FULL - GAS_LOW)).min(4) as u8
}

/// Does a blimp with its foot at `foot` stand on something: any of the 3 x 3 cells just under its hull
/// is not air (ground, or a water or lava surface; a `Flying` entity never sets `OnGround`). The whole
/// footprint counts, so a hull resting on a ledge or a single block under one corner is supported
/// (landing, the low-gas sink and Crouch stop there; the rider may get off and the blimp be recovered).
pub fn grounded(world: &World, foot: Vec3) -> bool {
    let below = (foot - Vec3::new(0.0, 0.05, 0.0)).floor();
    let (x, y, z) = (below.x as i32, below.y as i32, below.z as i32);
    (-1..=1).any(|dx| (-1..=1).any(|dz| world.get_block(x + dx, y, z + dz) != crate::block::AIR))
}

/// Review fix 3 — a climb stops under a roof: entity physics only collides downward, so `steer` stops the
/// hull's top at the bottom of the first non-air cell above any of its 3 x 3 columns.
pub fn roof_clamp(world: &World, foot: Vec3, vy: f32) -> f32 {
    if vy <= 0.0 {
        return vy;
    }
    let top = foot.y + HULL_HEIGHT;
    let next = top.ceil() as i32;
    if top + vy <= next as f32 {
        return vy;
    }
    let (x, z) = (foot.x.floor() as i32, foot.z.floor() as i32);
    if (-1..=1).any(|dx| (-1..=1).any(|dz| world.get_block(x + dx, next, z + dz) != crate::block::AIR)) {
        (next as f32 - top).max(0.0)
    } else {
        vy
    }
}

/// Is a Gas Works record within [`REFILL_REACH`] of `foot` standing over its block and working at `tick`.
pub fn near_working_gas_works(world: &World, foot: Vec3, tick: u64) -> bool {
    use crate::places::works;
    let c = foot.floor();
    let (x, y, z) = (c.x as i32, c.y as i32, c.z as i32);
    let r = REFILL_REACH;
    world.places.machines.range((x - r, i32::MIN, i32::MIN)..=(x + r, i32::MAX, i32::MAX)).any(|(&cell, m)| {
        m.kind == works::GAS_WORKS_KIND
            && (cell.1 - y).abs() <= r
            && (cell.2 - z).abs() <= r
            && works::holds_its_kind(world, cell, m)
            && works::is_working(m, tick)
    })
}

/// The wind's nudge at height `y` from the authority's sea-level `wind` sample: [`WIND_NUDGE`] x its
/// speed along its 8-point direction (0 = north = -z, clockwise).
pub fn wind_nudge(wind: crate::wind::WindSample, y: i32) -> Vec3 {
    let s = crate::wind::with_altitude(wind, y);
    let a = f32::from(s.direction % 8) * std::f32::consts::FRAC_PI_4;
    Vec3::new(a.sin(), 0.0, -a.cos()) * (WIND_NUDGE * s.speed)
}

/// Steer ridden blimp `mount` one tick (from `riding::steer`, before entity physics). Burns 1 gas. Crouch
/// while grounded gets the rider off; aloft it only descends. Hooked: it holds still.
pub fn steer(ecs: &mut hecs::World, world: &World, mount: hecs::Entity, input: &crate::riding::SeatInput) -> Option<crate::riding::Dismount> {
    let foot = ecs.get::<&Position>(mount).ok()?.0;
    let on = grounded(world, foot);
    let (low, hooked, wind) = {
        let mut data = ecs.get::<&mut BlimpData>(mount).ok()?;
        data.gas = data.gas.saturating_sub(1);
        (data.gas <= GAS_LOW, data.hooked, data.wind)
    };
    if input.sneak && on {
        return Some(crate::riding::Dismount::Sneak);
    }
    let v = if hooked {
        Vec3::ZERO
    } else {
        let h = input.direction().normalize_or_zero() * STEER_SPEED + wind;
        let mut vy = if input.sneak {
            -CLIMB_SPEED
        } else if input.jump && !low {
            CLIMB_SPEED
        } else if low {
            -LOW_SINK
        } else {
            0.0
        };
        if on {
            vy = vy.max(0.0);
        }
        vy = vy.min(CEILING_FOOT_Y as f32 - foot.y);
        vy = roof_clamp(world, foot, vy);
        Vec3::new(h.x, vy, h.z)
    };
    if let Ok(mut vel) = ecs.get::<&mut Velocity>(mount) {
        vel.0 = v;
    }
    None
}

/// The species pass's turn for every blimp (every path, once a tick): refill one standing within reach
/// of a working Gas Works; hold an unridden one still (it hovers and burns nothing); give a ridden one
/// this tick's wind nudge for [`steer`].
///
/// P3 — first, a blimp is hooked this tick when any body's rope cell (`rope_cells`) is its keel (the
/// caller then rebuilds [`World::sky_hulls`] with [`sky_hulls`]).
pub fn rest(ecs: &mut hecs::World, world: &World, tick: u64, wind: crate::wind::WindSample, rope_cells: &[glam::IVec3]) {
    for (_, (pos, vel, data, ridden)) in ecs
        .query::<(&Position, &mut Velocity, &mut BlimpData, Option<&crate::entity::Ridden>)>()
        .iter()
    {
        data.hooked = rope_cells.contains(&SkyHull::at(pos.0).keel);
        if grounded(world, pos.0) && near_working_gas_works(world, pos.0, tick) {
            data.gas = (data.gas + REFILL_PER_TICK).min(GAS_FULL);
        }
        if ridden.is_some() {
            data.wind = if data.hooked { Vec3::ZERO } else { wind_nudge(wind, pos.0.y.floor() as i32) };
        } else {
            data.wind = Vec3::ZERO;
            vel.0 = Vec3::ZERO;
        }
    }
}

/// Tier 3 S8b P3 — a blimp's hull as a grapple sees it: its keel (the foot cell, where a hook takes
/// it, on the face below) and the box its hull cells fill ([`hull_cells`]: 3 x 3 columns round the
/// foot cell, 3 high). Kept in [`World::sky_hulls`], never saved or sent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyHull {
    pub keel: glam::IVec3,
    pub min: Vec3,
    pub max: Vec3,
}

impl SkyHull {
    /// The hull of a blimp whose foot stands at `foot`.
    pub fn at(foot: Vec3) -> Self {
        let keel = foot.floor().as_ivec3();
        let k = keel.as_vec3();
        Self { keel, min: k + Vec3::new(-1.0, 0.0, -1.0), max: k + Vec3::new(2.0, 3.0, 2.0) }
    }

    /// How far along unit `dir` from `eye` the ray enters this hull, if it does ahead of the eye
    /// (an eye inside the hull sees nothing of it).
    pub fn ray_entry(&self, eye: Vec3, dir: Vec3) -> Option<f32> {
        let (mut t0, mut t1) = (f32::NEG_INFINITY, f32::INFINITY);
        for a in 0..3 {
            let (o, d, lo, hi) = (eye[a], dir[a], self.min[a], self.max[a]);
            if d.abs() < 1e-9 {
                if o < lo || o > hi {
                    return None;
                }
            } else {
                let (a0, a1) = ((lo - o) / d, (hi - o) / d);
                t0 = t0.max(a0.min(a1));
                t1 = t1.min(a0.max(a1));
            }
        }
        (t0 > 0.0 && t0 <= t1).then_some(t0)
    }
}

/// Is `mount` a blimp?
pub fn is_blimp(ecs: &hecs::World, mount: hecs::Entity) -> bool {
    ecs.get::<&BlimpData>(mount).is_ok()
}

/// Tier 3 S8b P3b — G from a blimp's seat with a Grappling Hook in the off-hand (`off_hook`): the
/// rider gets off (`riding::unmount`; not `riding::settle`, which would drop the body to ground up to
/// 8 below) and hangs on a rope from the keel's underside
/// (`grapple::FACE_DOWN`), its length the hand-to-anchor distance clamped as a fired rope's; the rope
/// rules then hang the body. With no hook, or a mount that is not a blimp, nothing happens (the rider
/// stays seated) and it answers `false`. The caller empties its own seat field first (and a server
/// fences the body before it, since a fence cuts the rope).
pub fn rope_down(
    ecs: &mut hecs::World,
    mount: hecs::Entity,
    ride: &mut crate::riding::RideState,
    body: &mut crate::physics::Player,
    off_hook: bool,
) -> bool {
    if !off_hook || !is_blimp(ecs, mount) {
        return false;
    }
    let Some(foot) = ecs.get::<&Position>(mount).ok().map(|p| p.0) else { return false };
    crate::riding::unmount(ecs, mount, ride);
    body.velocity = Vec3::ZERO;
    body.reset_fall();
    let mut rope = crate::grapple::Rope { cell: SkyHull::at(foot).keel, face: crate::grapple::FACE_DOWN, length: crate::grapple::MIN_LEN, taut: false };
    rope.length = (rope.anchor() - (body.pos + crate::grapple::HAND)).length().clamp(crate::grapple::MIN_LEN, crate::grapple::MAX_LEN);
    body.rope = Some(rope);
    true
}

/// The hulls of every blimp in `ecs`, for [`World::sky_hulls`].
pub fn sky_hulls(ecs: &hecs::World) -> Vec<SkyHull> {
    ecs.query::<(&Position, &BlimpData)>().iter().map(|(_, (p, _))| SkyHull::at(p.0)).collect()
}

/// Spawn a blimp standing at `foot` (the middle of its foot cell's floor), holding `gas` (capped full).
pub fn spawn(ecs: &mut hecs::World, foot: Vec3, gas: u32) -> hecs::Entity {
    ecs.spawn((
        Position(foot),
        Velocity(Vec3::ZERO),
        MobKind(MobType::Blimp),
        Hitbox { width: HULL_WIDTH, height: HULL_HEIGHT },
        OnGround(false),
        Flying,
        BlimpData { gas: gas.min(GAS_FULL), hooked: false, wind: Vec3::ZERO },
    ))
}

/// The cells a blimp standing in foot cell `cell` fills: 3 x 3 columns, 3 high.
fn hull_cells(cell: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    (-1..=1).flat_map(move |dx| (0..3).flat_map(move |dy| (-1..=1).map(move |dz| [cell[0] + dx, cell[1] + dy, cell[2] + dz])))
}

/// May an Envelope make a blimp standing in foot cell `cell`: every chunk of the hull is loaded, every
/// hull cell is air, the hull is under the ceiling, and no other blimp's hull overlaps it (a hull is not
/// a block, so the air check alone would let two blimps stand in one place).
pub fn can_place(world: &World, ecs: &hecs::World, cell: [i32; 3]) -> bool {
    if cell[1] < 0 || cell[1] > CEILING_FOOT_Y {
        return false;
    }
    let clear = hull_cells(cell).all(|c| {
        let (cx, cy, cz) = World::block_to_chunk(c[0], c[1], c[2]);
        world.has_chunk(cx, cy, cz) && world.get_block(c[0], c[1], c[2]) == crate::block::AIR
    });
    // Review fix 4 — the block it stands on must still be there (a joiner's place can arrive after the
    // clicked block was broken; an unsupported empty blimp could never be punched back).
    let supported = world.get_block(cell[0], cell[1] - 1, cell[2]) != crate::block::AIR;
    clear && supported && !blimp_in_hull(ecs, cell)
}

/// Does another blimp's hull overlap the hull standing in foot cell `cell`: two 3 x 3 x 3 hulls overlap
/// when their foot cells are within 2 on every axis.
fn blimp_in_hull(ecs: &hecs::World, cell: [i32; 3]) -> bool {
    ecs.query::<(&Position, &BlimpData)>().iter().any(|(_, (p, _))| {
        let f = p.0.floor();
        (f.x as i32 - cell[0]).abs() <= 2 && (f.y as i32 - cell[1]).abs() <= 2 && (f.z as i32 - cell[2]).abs() <= 2
    })
}

/// Make an empty blimp standing in foot cell `cell` (checked with [`can_place`]).
pub fn place(ecs: &mut hecs::World, cell: [i32; 3]) -> hecs::Entity {
    spawn(ecs, Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32, cell[2] as f32 + 0.5), 0)
}

/// May blimp `e` go back to an Envelope: it is a blimp, nobody rides it, no rope holds it, and the cell
/// under its foot is not air (ground, or a water or lava surface).
pub fn can_recover(ecs: &hecs::World, world: &World, e: hecs::Entity) -> bool {
    let Ok(data) = ecs.get::<&BlimpData>(e) else { return false };
    if data.hooked || ecs.get::<&crate::entity::Ridden>(e).is_ok() {
        return false;
    }
    let Ok(pos) = ecs.get::<&Position>(e) else { return false };
    grounded(world, pos.0)
}

/// Punch blimp `e`: if it [`can_recover`], it is gone and one Envelope drops where it stood (its gas is
/// lost). `true` when it came back.
pub fn recover(ecs: &mut hecs::World, world: &World, e: hecs::Entity) -> bool {
    if !can_recover(ecs, world, e) {
        return false;
    }
    let Ok(at) = ecs.get::<&Position>(e).map(|p| p.0) else { return false };
    let _ = ecs.despawn(e);
    crate::entity::spawn_item(ecs, at, ItemStack::new_material(MaterialId::BlimpEnvelope, 1), e.id());
    true
}

/// Is `item` a Blimp Envelope.
pub fn is_envelope(item: &crate::item::Item) -> bool {
    matches!(item, crate::item::Item::Material(MaterialId::BlimpEnvelope))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crafting::{CraftSlot, BLIMP_ENVELOPE_PATTERN};
    use crate::item::Item;

    const FLOOR: i32 = 64;

    /// The mob roster's speed (blocks a second) is the steer's, so the toml cannot drift from it.
    #[test]
    fn the_roster_speed_is_the_steer_speed() {
        let def = crate::mob::mob_def(crate::mob::MobType::Blimp);
        assert!((def.speed - STEER_SPEED * 20.0).abs() < 1e-4, "blimp.toml speed {} vs steer {}", def.speed, STEER_SPEED * 20.0);
    }

    /// A stone floor under (x, z) in -3..=3 (it conjures the chunks), and an ECS.
    fn ground() -> (World, hecs::World) {
        let mut w = World::new();
        for x in -3..=3 {
            for z in -3..=3 {
                w.set_block(x, FLOOR, z, crate::block::STONE);
            }
        }
        (w, hecs::World::new())
    }

    fn envelopes_dropped(ecs: &hecs::World) -> u32 {
        ecs.query::<&crate::entity::ItemEntity>()
            .iter()
            .filter(|(_, i)| is_envelope(&i.stack.item))
            .map(|(_, i)| u32::from(i.stack.count))
            .sum()
    }

    #[test]
    fn the_envelope_recipe_makes_one_envelope() {
        let got = crate::crafting::match_recipe(&BLIMP_ENVELOPE_PATTERN).expect("the Envelope pattern crafts");
        assert_eq!(got.item, Item::Material(MaterialId::BlimpEnvelope));
        assert_eq!(got.count, 1);
        assert_eq!(got.item.max_stack(), 1, "one Envelope a slot");
        // Near miss: the iron ingot gone from the middle crafts no Envelope.
        let mut near = BLIMP_ENVELOPE_PATTERN;
        near[1][1] = CraftSlot::Empty;
        assert!(
            crate::crafting::match_recipe(&near).is_none_or(|s| !is_envelope(&s.item)),
            "no Envelope without the iron"
        );
        assert_eq!(MaterialId::try_from(169u16), Ok(MaterialId::BlimpEnvelope), "wire 169");
        assert_eq!(Item::Material(MaterialId::BlimpEnvelope).name(&crate::block::BlockRegistry::new()), "Blimp Envelope");
    }

    #[test]
    fn an_envelope_places_an_empty_blimp_and_punching_it_grounded_gives_the_envelope_back() {
        let (w, mut ecs) = ground();
        let cell = [0, FLOOR + 1, 0];
        assert!(can_place(&w, &ecs, cell), "air above a stone floor holds a hull");
        let b = place(&mut ecs, cell);
        assert_eq!(ecs.get::<&BlimpData>(b).map(|d| d.gas).ok(), Some(0), "a new blimp has no gas");
        assert!(ecs.get::<&crate::combat::Health>(b).is_err(), "no Health");
        assert!(recover(&mut ecs, &w, b), "unridden, grounded, unhooked: it comes back");
        assert!(!ecs.contains(b), "the blimp is gone");
        assert_eq!(envelopes_dropped(&ecs), 1, "one Envelope drops");
        // Place-then-punch is never a refill: the next one placed is empty again.
        let b2 = place(&mut ecs, cell);
        assert_eq!(ecs.get::<&BlimpData>(b2).map(|d| d.gas).ok(), Some(0));
        // One hull, one blimp: a second hull overlapping it is refused, one clear of it is not.
        assert!(!can_place(&w, &ecs, cell), "the same cell");
        assert!(!can_place(&w, &ecs, [cell[0] + 2, cell[1], cell[2] - 2]), "an overlapping corner");
        assert!(can_place(&w, &ecs, [cell[0] + 3, cell[1], cell[2]]), "the next hull along");
    }

    #[test]
    fn a_blimp_needs_a_clear_loaded_hull_under_the_ceiling() {
        let (mut w, ecs) = ground();
        assert!(!can_place(&w, &ecs, [0, FLOOR, 0]), "inside the floor");
        w.set_block(1, FLOOR + 3, 1, crate::block::STONE);
        assert!(!can_place(&w, &ecs, [0, FLOOR + 1, 0]), "a block in the hull's top corner");
        assert!(!can_place(&w, &ecs, [500, FLOOR + 1, 500]), "an unloaded column");
        assert!(!can_place(&w, &ecs, [0, CEILING_FOOT_Y + 1, 0]), "over the ceiling");
    }

    #[test]
    fn a_ridden_airborne_or_hooked_blimp_cannot_be_recovered() {
        let (w, mut ecs) = ground();
        let ridden = place(&mut ecs, [0, FLOOR + 1, 0]);
        ecs.insert_one(ridden, crate::entity::Ridden).unwrap();
        assert!(!recover(&mut ecs, &w, ridden) && ecs.contains(ridden), "ridden");
        let airborne = spawn(&mut ecs, Vec3::new(0.5, (FLOOR + 6) as f32, 0.5), GAS_FULL);
        assert!(!recover(&mut ecs, &w, airborne) && ecs.contains(airborne), "in the air");
        let hooked = place(&mut ecs, [2, FLOOR + 1, 2]);
        ecs.get::<&mut BlimpData>(hooked).unwrap().hooked = true;
        assert!(!recover(&mut ecs, &w, hooked) && ecs.contains(hooked), "a rope holds it");
        assert_eq!(envelopes_dropped(&ecs), 0);
    }

    #[test]
    fn a_blimp_round_trips_through_save_with_its_gas() {
        let (_, mut ecs) = ground();
        spawn(&mut ecs, Vec3::new(3.5, 80.0, -2.5), 1234);
        let rows = crate::save::pet_rows(&ecs, None).unwrap();
        assert_eq!(rows.len(), 1, "the blimp is a pet-list row");
        assert_eq!(rows[0].data, crate::save::SavedTamedPetData::Blimp { gas: 1234 });
        let bytes = bincode::serialize(&rows).unwrap();
        let back: Vec<crate::save::SavedTamedPet> = bincode::deserialize(&bytes).unwrap();
        let mut fresh = hecs::World::new();
        crate::steed_save::restore_pets(&mut fresh, &back, true).unwrap();
        let got: Vec<_> = fresh.query::<(&Position, &BlimpData, &MobKind)>().iter().map(|(_, (p, d, k))| (p.0, d.gas, k.0)).collect();
        assert_eq!(got, vec![(Vec3::new(3.5, 80.0, -2.5), 1234, MobType::Blimp)]);
        assert!(fresh.query::<&crate::combat::Health>().iter().next().is_none(), "restored with no Health");
        // Footer 87 was S8b's (89 is this build's, Tier 3 books); footer 86's world still opens.
        assert_eq!(crate::save_format::SAVE_FORMAT_VERSION, 89);
        assert!(crate::save_format::check_version(Some(86)).is_ok());
        assert_eq!(crate::save_format::allowed_field_counts(86), &[69]);
    }

    #[test]
    fn the_envelope_never_takes_a_sats_price() {
        let env = ItemStack::new_material(MaterialId::BlimpEnvelope, 1);
        assert!(crate::economy::never_for_sats(&env.item));
        assert!(!crate::economy::is_chance_drop(&env.item), "not a chance drop: its own reason");
        assert!(!crate::economy::never_for_sats(&Item::Material(MaterialId::IronIngot)));
        assert!(crate::bazaar::sell_quote(&env).is_none(), "the Bazaar pays no sats for it");
        assert!(!crate::vendor::slot_accepts_for_mode(crate::vendor::VendorMode::Sell, &env), "no sats listing");
        assert!(crate::vendor::slot_accepts_for_mode(crate::vendor::VendorMode::Barter, &env), "Barter is allowed");
    }

    #[test]
    fn nothing_damages_a_blimp() {
        let (w, mut ecs) = ground();
        let b = place(&mut ecs, [0, FLOOR + 1, 0]);
        let registry = crate::block::BlockRegistry::new();
        crate::explosion::apply_mob_blast_damage(&mut ecs, &w, &registry, (1, FLOOR + 1, 0));
        assert!(ecs.contains(b) && ecs.get::<&crate::combat::Health>(b).is_err(), "a blast passes it by");
        let p = ecs.get::<&Position>(b).unwrap().0;
        crate::entity::tick_entities(&mut ecs, &w, &registry);
        assert_eq!(ecs.get::<&Position>(b).unwrap().0, p, "it sits where it was placed");
    }

    // ---- P2: ride, gas, steer, wind, sink, refill ----

    use crate::riding::{Dismount, RideState, SeatInput};

    fn keys(forward: f32, jump: bool, sneak: bool) -> SeatInput {
        SeatInput { forward, right: 0.0, yaw: std::f32::consts::PI, sneak, jump }
    }

    /// A blimp with `gas` at foot height `y` over the floor (feet at FLOOR + 1).
    fn aloft(world: &World, ecs: &mut hecs::World, y: f32, gas: u32) -> hecs::Entity {
        let _ = world;
        spawn(ecs, Vec3::new(0.5, y, 0.5), gas)
    }

    /// One authority tick: the species pass (`rest`), then the seat's steer if ridden, then physics.
    fn tick(world: &World, ecs: &mut hecs::World, b: hecs::Entity, input: Option<&SeatInput>, wind: crate::wind::WindSample, t: u64) -> Option<Dismount> {
        tick_roped(world, ecs, b, input, wind, t, &[])
    }

    /// [`tick`] with these rope cells out this tick (P3).
    fn tick_roped(world: &World, ecs: &mut hecs::World, b: hecs::Entity, input: Option<&SeatInput>, wind: crate::wind::WindSample, t: u64, ropes: &[glam::IVec3]) -> Option<Dismount> {
        rest(ecs, world, t, wind, ropes);
        let off = input.and_then(|k| crate::riding::steer(ecs, world, b, k, &mut RideState::default()));
        crate::entity::tick_entities(ecs, world, &crate::block::BlockRegistry::new());
        off
    }

    fn ride(ecs: &mut hecs::World, b: hecs::Entity) {
        assert_eq!(crate::riding::may_mount(ecs, b), Ok(()), "a blimp may be ridden");
        crate::riding::mount(ecs, b, &mut RideState::default());
    }

    fn gas(ecs: &hecs::World, b: hecs::Entity) -> u32 {
        ecs.get::<&BlimpData>(b).unwrap().gas
    }

    fn pos(ecs: &hecs::World, b: hecs::Entity) -> Vec3 {
        ecs.get::<&Position>(b).unwrap().0
    }

    const CALM: crate::wind::WindSample = crate::wind::WindSample::CALM;

    #[test]
    fn gas_burns_only_while_ridden() {
        let (world, mut ecs) = ground();
        let b = aloft(&world, &mut ecs, 70.0, 5_000);
        for t in 0..100 {
            tick(&world, &mut ecs, b, None, CALM, t);
        }
        assert_eq!(gas(&ecs, b), 5_000, "unridden: no burn");
        assert_eq!(pos(&ecs, b), Vec3::new(0.5, 70.0, 0.5), "unridden: it hovers where it is");
        ride(&mut ecs, b);
        for t in 0..100 {
            tick(&world, &mut ecs, b, Some(&keys(0.0, false, false)), CALM, t);
        }
        assert_eq!(gas(&ecs, b), 4_900, "ridden: 1 a tick");
    }

    #[test]
    fn low_gas_sinks_gently_and_never_falls() {
        let (mut world, mut ecs) = ground();
        let b = aloft(&world, &mut ecs, (FLOOR + 11) as f32, 0);
        ride(&mut ecs, b);
        let mut last = pos(&ecs, b).y;
        for t in 0..800 {
            tick(&world, &mut ecs, b, Some(&keys(0.0, true, false)), CALM, t);
            let y = pos(&ecs, b).y;
            assert!(last - y <= LOW_SINK + 1e-4, "it sinks at most {LOW_SINK} a tick: {last} -> {y}");
            assert!(y <= last + 1e-6, "Space does not climb on low gas");
            last = y;
        }
        assert!((last - (FLOOR + 1) as f32).abs() < 0.05, "it landed on the floor: {last}");
        for t in 0..20 {
            tick(&world, &mut ecs, b, Some(&keys(0.0, false, false)), CALM, t);
        }
        assert!((pos(&ecs, b).y - last).abs() < 1e-4, "and stays there");
        // Over water it stops at the surface.
        for x in -3..=3 {
            for z in -3..=3 {
                world.set_block(x, FLOOR + 1, z, crate::block::WATER);
            }
        }
        let b2 = aloft(&world, &mut ecs, (FLOOR + 5) as f32, 0);
        for t in 0..400 {
            rest(&mut ecs, &world, t, CALM, &[]);
            crate::riding::steer(&mut ecs, &world, b2, &keys(0.0, false, false), &mut RideState::default());
            crate::entity::tick_entities(&mut ecs, &world, &crate::block::BlockRegistry::new());
        }
        let y = pos(&ecs, b2).y;
        assert!(y >= (FLOOR + 2) as f32 - 1e-3 && y < (FLOOR + 2) as f32 + 0.05, "it rests on the water's surface: {y}");
    }

    #[test]
    fn space_climbs_crouch_descends_and_the_ceiling_holds() {
        let (world, mut ecs) = ground();
        let b = aloft(&world, &mut ecs, 80.0, GAS_FULL);
        ride(&mut ecs, b);
        tick(&world, &mut ecs, b, Some(&keys(0.0, true, false)), CALM, 0);
        assert!((pos(&ecs, b).y - (80.0 + CLIMB_SPEED)).abs() < 1e-4, "Space climbs {CLIMB_SPEED}");
        tick(&world, &mut ecs, b, Some(&keys(0.0, false, true)), CALM, 1);
        assert!((pos(&ecs, b).y - 80.0).abs() < 1e-4, "Crouch descends {CLIMB_SPEED}");
        tick(&world, &mut ecs, b, Some(&keys(0.0, false, false)), CALM, 2);
        assert!((pos(&ecs, b).y - 80.0).abs() < 1e-4, "no key: it holds its height");
        // A ridden blimp takes the altitude wind every tick (calm weather still blows a little at y 80), so the
        // forward step is measured from where the last tick left it: the steer plus that tick's nudge.
        let before = pos(&ecs, b);
        tick(&world, &mut ecs, b, Some(&keys(1.0, false, false)), CALM, 3);
        let nudge = wind_nudge(CALM, 80);
        let step = pos(&ecs, b) - before;
        assert!((step.z - (STEER_SPEED + nudge.z)).abs() < 1e-4, "the look (+z) steers it at {STEER_SPEED} plus the nudge {nudge:?}: {step:?}");
        assert!((step.x - nudge.x).abs() < 1e-4, "{step:?}");
        ecs.get::<&mut Position>(b).unwrap().0.y = CEILING_FOOT_Y as f32 - 0.02;
        for t in 0..20 {
            tick(&world, &mut ecs, b, Some(&keys(0.0, true, false)), CALM, t);
        }
        assert!(pos(&ecs, b).y <= CEILING_FOOT_Y as f32 + 1e-4, "the ceiling holds: {}", pos(&ecs, b).y);
    }

    #[test]
    fn crouch_aloft_does_not_dismount_crouch_grounded_does() {
        let (world, mut ecs) = ground();
        let b = aloft(&world, &mut ecs, (FLOOR + 3) as f32, GAS_FULL);
        ride(&mut ecs, b);
        assert_eq!(tick(&world, &mut ecs, b, Some(&keys(0.0, false, true)), CALM, 0), None, "aloft: Crouch only descends");
        let mut off = None;
        for t in 1..100 {
            off = tick(&world, &mut ecs, b, Some(&keys(0.0, false, true)), CALM, t);
            if off.is_some() {
                break;
            }
        }
        assert_eq!(off, Some(Dismount::Sneak), "grounded: Crouch gets the rider off");
        assert!(grounded(&world, pos(&ecs, b)));
    }

    /// S8b review fix 2 — support is the hull's whole 3 x 3 footprint: one block under a corner holds a
    /// low-gas blimp up, lets Crouch get the rider off, and lets it be recovered.
    #[test]
    fn one_block_under_a_hull_corner_supports_it() {
        let mut world = World::new();
        world.set_block(1, FLOOR, 1, crate::block::STONE);
        let mut ecs = hecs::World::new();
        let foot = Vec3::new(0.5, (FLOOR + 1) as f32, 0.5);
        assert!(grounded(&world, foot), "a block under the hull's corner is support");
        let b = spawn(&mut ecs, foot, GAS_LOW);
        ride(&mut ecs, b);
        for t in 0..10 {
            assert_eq!(tick(&world, &mut ecs, b, Some(&keys(0.0, false, false)), CALM, t), None);
        }
        assert!((pos(&ecs, b).y - foot.y).abs() < 1e-4, "low gas does not sink through its support: {}", pos(&ecs, b).y);
        assert_eq!(tick(&world, &mut ecs, b, Some(&keys(0.0, false, true)), CALM, 10), Some(Dismount::Sneak), "Crouch gets off");
        crate::riding::unmount(&mut ecs, b, &mut RideState::default());
        assert!(can_recover(&ecs, &world, b), "supported by a corner, it can be recovered");
    }

    #[test]
    fn it_refills_only_grounded_beside_a_working_gas_works() {
        use crate::places::works;
        const NOW: u64 = 100_000;
        let (mut world, mut ecs) = ground();
        let g = (3, FLOOR + 1, 0);
        world.set_block(g.0, g.1, g.2, crate::block::GAS_WORKS);
        works::follow_block(&mut world, g, crate::block::AIR, crate::block::GAS_WORKS);
        let set_last = |world: &mut World, last: Option<u64>| world.places.machines.get_mut(&g).expect("the record").last_output_tick = last;
        let b = spawn(&mut ecs, Vec3::new(0.5, (FLOOR + 1) as f32, 0.5), 0);
        let one = |world: &World, ecs: &mut hecs::World| {
            ecs.get::<&mut BlimpData>(b).unwrap().gas = 0;
            rest(ecs, world, NOW, CALM, &[]);
            ecs.get::<&BlimpData>(b).unwrap().gas
        };
        set_last(&mut world, Some(NOW - 10));
        assert_eq!(one(&world, &mut ecs), REFILL_PER_TICK, "grounded, 3 blocks from a working Gas Works");
        ecs.get::<&mut BlimpData>(b).unwrap().gas = GAS_FULL - 5;
        rest(&mut ecs, &world, NOW, CALM, &[]);
        assert_eq!(gas(&ecs, b), GAS_FULL, "capped at full");
        set_last(&mut world, None);
        assert_eq!(one(&world, &mut ecs), 0, "a Gas Works never charged");
        set_last(&mut world, Some(NOW - works::WORKING_TICKS - 1));
        assert_eq!(one(&world, &mut ecs), 0, "a record too old to count as working");
        set_last(&mut world, Some(NOW - 10));
        world.set_block(g.0, g.1, g.2, crate::block::STONE);
        assert_eq!(one(&world, &mut ecs), 0, "a record not over its Gas Works");
        world.set_block(g.0, g.1, g.2, crate::block::GAS_WORKS);
        ecs.get::<&mut Position>(b).unwrap().0 = Vec3::new(-0.5, (FLOOR + 1) as f32, 0.5);
        assert_eq!(one(&world, &mut ecs), 0, "4 blocks away");
        ecs.get::<&mut Position>(b).unwrap().0 = Vec3::new(0.5, (FLOOR + 2) as f32, 0.5);
        assert_eq!(one(&world, &mut ecs), 0, "aloft");
    }

    #[test]
    fn the_wind_nudges_a_ridden_blimp_only() {
        let (world, mut ecs) = ground();
        let gale = crate::wind::WindSample { speed: 1.0, direction: 2 }; // east: +x
        let b = aloft(&world, &mut ecs, 80.0, GAS_FULL);
        for t in 0..10 {
            tick(&world, &mut ecs, b, None, gale, t);
        }
        assert_eq!(pos(&ecs, b), Vec3::new(0.5, 80.0, 0.5), "unridden: the wind does not move it");
        ride(&mut ecs, b);
        for t in 0..10 {
            tick(&world, &mut ecs, b, Some(&keys(0.0, false, false)), gale, t);
        }
        let dx = pos(&ecs, b).x - 0.5;
        assert!((dx - 10.0 * WIND_NUDGE).abs() < 1e-3, "ridden: {WIND_NUDGE} a tick downwind: {dx}");
        let at = pos(&ecs, b);
        let keel = SkyHull::at(at).keel;
        for t in 0..10 {
            tick_roped(&world, &mut ecs, b, Some(&keys(1.0, true, false)), gale, t, &[keel]);
        }
        assert_eq!(pos(&ecs, b), at, "hooked: it holds still");
    }

    #[test]
    fn the_gas_band_is_zero_when_low_then_quarters() {
        assert_eq!(gas_band(0), 0);
        assert_eq!(gas_band(GAS_LOW), 0);
        assert_eq!(gas_band(GAS_LOW + 1), 1);
        assert_eq!(gas_band(GAS_FULL), 4);
        assert_eq!(crate::riding::mount_toast(MobType::Blimp, false), MOUNT_HINT);
    }

    // ---- P3: the grapple on the blimp ----

    use crate::grapple::{self, AnchorState};

    fn keel_of(ecs: &hecs::World, b: hecs::Entity) -> glam::IVec3 {
        SkyHull::at(pos(ecs, b)).keel
    }

    #[test]
    fn a_hooked_blimp_holds_still() {
        let (world, mut ecs) = ground();
        let gale = crate::wind::WindSample { speed: 1.0, direction: 2 };
        let b = aloft(&world, &mut ecs, (FLOOR + 10) as f32, GAS_FULL);
        ride(&mut ecs, b);
        let at = pos(&ecs, b);
        let keel = keel_of(&ecs, b);
        let fuel = gas(&ecs, b);
        for t in 0..20 {
            assert_eq!(tick_roped(&world, &mut ecs, b, Some(&keys(1.0, true, false)), gale, t, &[keel]), None);
            assert_eq!(pos(&ecs, b), at, "tick {t}: keys held and a gale, but the rope holds it");
        }
        assert!(ecs.get::<&BlimpData>(b).unwrap().hooked, "it knows it is hooked");
        assert!(gas(&ecs, b) < fuel, "a ridden blimp still burns while it waits");
        assert_eq!(tick_roped(&world, &mut ecs, b, Some(&keys(1.0, true, false)), gale, 20, &[keel + glam::IVec3::X]), None);
        assert_ne!(pos(&ecs, b), at, "a rope on another cell holds nothing");
        let at = pos(&ecs, b);
        tick(&world, &mut ecs, b, Some(&keys(1.0, true, false)), gale, 21);
        assert!(pos(&ecs, b).y > at.y && !ecs.get::<&BlimpData>(b).unwrap().hooked, "released: it climbs again");
    }

    #[test]
    fn a_low_gas_blimp_under_a_rope_holds_until_released_then_sinks() {
        let (world, mut ecs) = ground();
        let b = aloft(&world, &mut ecs, (FLOOR + 10) as f32, GAS_LOW);
        ride(&mut ecs, b);
        let at = pos(&ecs, b);
        let keel = keel_of(&ecs, b);
        for t in 0..40 {
            tick_roped(&world, &mut ecs, b, Some(&keys(0.0, false, false)), CALM, t, &[keel]);
        }
        assert_eq!(pos(&ecs, b), at, "low on gas, but the rope holds it up");
        for t in 40..60 {
            tick(&world, &mut ecs, b, Some(&keys(0.0, false, false)), CALM, t);
        }
        let dy = at.y - pos(&ecs, b).y;
        assert!((dy - 20.0 * LOW_SINK).abs() < 1e-3, "released: it sinks {LOW_SINK} a tick: {dy}");
    }

    #[test]
    fn a_rope_on_a_blimp_holds_and_lets_go_when_it_is_recovered_or_gone() {
        let reg = crate::block::BlockRegistry::new();
        let (mut world, mut ecs) = ground();
        // Aloft, hooked from below: the keel's underside.
        let b = aloft(&world, &mut ecs, (FLOOR + 8) as f32, GAS_FULL);
        world.sky_hulls = sky_hulls(&ecs);
        let foot = Vec3::new(0.5, (FLOOR + 1) as f32, 0.5);
        let eye = foot + Vec3::Y * 1.6;
        let rope = grapple::fire(eye, Vec3::Y, foot, &world, &reg).expect("the hook takes the hull");
        assert_eq!((rope.cell, rope.face), (keel_of(&ecs, b), grapple::FACE_DOWN));
        assert!(grapple::cell_in_domain(rope.cell));
        assert_eq!(grapple::anchor_state(&rope, &world, &reg), AnchorState::Holds, "the keel cell is air, but the hull holds");
        // It moves: the keel cell is air and the rope goes as Broken.
        ecs.get::<&mut Position>(b).unwrap().0.x += 2.0;
        world.sky_hulls = sky_hulls(&ecs);
        assert_eq!(grapple::anchor_state(&rope, &world, &reg), AnchorState::Broken, "moved");
        // Gone.
        ecs.despawn(b).unwrap();
        world.sky_hulls = sky_hulls(&ecs);
        assert_eq!(grapple::anchor_state(&rope, &world, &reg), AnchorState::Broken, "gone");
        // Grounded, hooked from the side: a block nearer than the hull wins.
        let g = spawn(&mut ecs, Vec3::new(0.5, (FLOOR + 1) as f32, 0.5), GAS_FULL);
        world.sky_hulls = sky_hulls(&ecs);
        let side = Vec3::new(-2.5, (FLOOR + 1) as f32, 0.5);
        let rope = grapple::fire(side + Vec3::Y * 1.6, Vec3::X, side, &world, &reg).expect("the hull's side");
        assert_eq!(rope.cell, keel_of(&ecs, g), "any face of the hull hooks its keel");
        world.set_block(-2, FLOOR + 2, 0, crate::block::STONE);
        let nearer = grapple::fire(Vec3::new(-2.9, (FLOOR + 2) as f32 + 0.6, 0.5), Vec3::X, side, &world, &reg);
        assert_eq!(nearer.map(|r| r.cell), Some(glam::IVec3::new(-2, FLOOR + 2, 0)), "a block in the way is nearer: it takes the hook");
        world.set_block(-2, FLOOR + 2, 0, crate::block::AIR);
        world.set_block(-3, FLOOR + 3, 0, crate::block::STONE);
        let stopped = grapple::fire(Vec3::new(-3.5, (FLOOR + 2) as f32 + 0.6, 0.5), Vec3::X, side, &world, &reg);
        assert_eq!(stopped.map(|r| r.cell), Some(keel_of(&ecs, g)), "a block beside the ray does not");
        // Recovery is refused while the rope holds it, then it comes back and the rope lets go.
        rest(&mut ecs, &world, 0, CALM, &[rope.cell]);
        assert!(!recover(&mut ecs, &world, g) && ecs.contains(g), "hooked: no recovery");
        rest(&mut ecs, &world, 1, CALM, &[]);
        assert!(recover(&mut ecs, &world, g), "unhooked: it comes back");
        world.sky_hulls = sky_hulls(&ecs);
        assert_eq!(grapple::anchor_state(&rope, &world, &reg), AnchorState::Broken, "recovered");
    }

    /// A rider seated on a blimp at foot `y`, its body pinned to the seat as the follow does.
    fn seated_rider(world: &World, ecs: &mut hecs::World, y: f32) -> (hecs::Entity, RideState, crate::physics::Player) {
        let b = aloft(world, ecs, y, GAS_FULL);
        let mut ride = RideState::default();
        assert_eq!(crate::riding::may_mount(ecs, b), Ok(()));
        crate::riding::mount(ecs, b, &mut ride);
        let mut body = crate::physics::Player::new(pos(ecs, b));
        crate::riding::follow(ecs, b, &mut body);
        (b, ride, body)
    }

    #[test]
    fn g_while_riding_with_a_hook_climbs_out_onto_a_rope() {
        let reg = crate::block::BlockRegistry::new();
        let (mut world, mut ecs) = ground();
        let (b, mut ride, mut body) = seated_rider(&world, &mut ecs, (FLOOR + 14) as f32);
        let keel = keel_of(&ecs, b);
        assert!(rope_down(&mut ecs, b, &mut ride, &mut body, true), "a hook in the off-hand: out onto the rope");
        assert!(ecs.get::<&crate::entity::Ridden>(b).is_err(), "the blimp is no longer ridden");
        let rope = body.rope.expect("a rope out");
        assert_eq!((rope.cell, rope.face, rope.taut), (keel, grapple::FACE_DOWN, false));
        let hand = body.pos + grapple::HAND;
        let want = (rope.anchor() - hand).length().clamp(grapple::MIN_LEN, grapple::MAX_LEN);
        assert!((rope.length - want).abs() < 1e-4, "length {} is the hand-to-keel distance {want}", rope.length);
        // The rope rules hang the body below the keel, and the rope hooks the blimp.
        let cam = crate::camera::Camera::new(Vec3::ZERO, 1.0);
        for t in 0..60 {
            rest(&mut ecs, &world, t, CALM, &body.rope.map(|r| r.cell).into_iter().collect::<Vec<_>>());
            world.sky_hulls = sky_hulls(&ecs);
            body.tick(&crate::player_intent::PlayerIntent::default(), &cam, &world, &reg, crate::play_mode::PlayMode::Survival);
        }
        let rope = body.rope.expect("still hanging");
        assert!(ecs.get::<&BlimpData>(b).unwrap().hooked, "the rope hooks the blimp it came from");
        assert!(body.pos.y < keel.y as f32, "hanging below the keel: {}", body.pos.y);
        assert!((rope.anchor() - (body.pos + grapple::HAND)).length() <= rope.length + 0.05, "held by the rope");
        assert!(body.pos.y > FLOOR as f32 + 2.0, "aloft, not dropped to the floor");
    }

    #[test]
    fn without_a_hook_the_rider_stays_seated_aloft() {
        let reg = crate::block::BlockRegistry::new();
        let (world, mut ecs) = ground();
        let (b, mut ride, mut body) = seated_rider(&world, &mut ecs, (FLOOR + 14) as f32);
        let at = body.pos;
        assert!(!rope_down(&mut ecs, b, &mut ride, &mut body, false), "no hook: G does nothing");
        assert!(ecs.get::<&crate::entity::Ridden>(b).is_ok() && body.rope.is_none() && body.pos == at, "still seated, aloft");
        // Not a blimp: nothing either.
        let horse = ecs.spawn((MobKind(MobType::Horse), Position(Vec3::new(0.5, (FLOOR + 1) as f32, 0.5))));
        assert!(!rope_down(&mut ecs, horse, &mut ride, &mut body, true) && body.rope.is_none());
    }

    #[test]
    fn a_climb_stops_under_a_roof() {
        let (mut world, mut ecs) = ground();
        let foot_y = (FLOOR + 5) as f32;
        let roof = FLOOR + 5 + 3; // the cell right above the hull's top
        world.set_block(1, roof, 1, crate::block::STONE);
        let b = aloft(&world, &mut ecs, foot_y, GAS_FULL);
        ride(&mut ecs, b);
        for t in 0..40 {
            tick(&world, &mut ecs, b, Some(&keys(0.0, true, false)), CALM, t);
        }
        let y = pos(&ecs, b).y;
        assert!(y + HULL_HEIGHT <= roof as f32 + 1e-4, "the hull stops under the roof: top {}", y + HULL_HEIGHT);
    }

    #[test]
    fn an_envelope_needs_the_block_under_it() {
        let (mut world, ecs) = ground();
        let cell = [0, FLOOR + 1, 0];
        assert!(can_place(&world, &ecs, cell), "on the floor");
        world.set_block(0, FLOOR, 0, crate::block::AIR);
        assert!(!can_place(&world, &ecs, cell), "the block it was used on is gone");
    }

}
