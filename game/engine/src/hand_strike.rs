//! Tier 3 S2 step B1 — hand lighting (`docs/superpowers/specs/2026-11-15-living-world-tier3-the-turn.md`
//! §7.5, "Hand lighting"): flint and steel and the Magnesium Firestarter light a Blasting Keg's
//! fuse and set a flammable block alight, for a local seat (the arms in `game_loop`) and for a
//! Mirror joiner (a request served by `HostedServer::serve_strike`).
//!
//! This module holds what the two share, with no `GameState` and no transport in it, so a
//! library test drives it without a window:
//!
//! - the predicates: which blocks a strike answers (`tool_uses::strike_lights`), which items
//!   strike ([`hand_lighter`]: not a stick, whose friction is the campfire's) and when a Use
//!   press is a strike ([`use_strikes`]);
//! - the world rules: [`strike`] lights a keg's fuse or sets the struck block itself alight, and
//!   says whether it took; [`would_take`] asks the same without writing;
//! - a seat's strike with a hand ([`strike_by_hand`]): reads that hand's lighter, strikes, and
//!   wears flint and steel only when the strike took (the Firestarter never wears);
//! - a joined client's request ([`strike_request`]): nothing at all from a Strict seat (a legacy
//!   `ItemAction` from it closes its session, and Strict has no block use yet, T §15).
//!
//! Step B2 (what a place spares): the striker's standing key `by` goes through [`strike`] to the
//! keg's lighter row (`World::places.lighters`) and to `FireSystem::ignite`, and a guest's strike
//! on an authored block is refused before anything is paid ([`guest_refused`]).

use crate::block;
use crate::authorship::AuthorKey;
use crate::block_use::{lighter_of, Lighter};
use crate::fire::FireSystem;
use crate::hands::Hand;
use crate::item::Item;
use crate::joiner_actions::Asked;
use crate::player_slot::PlayerSlot;
use crate::protocol::{ItemAction, WireItem};
use crate::remote_client::RemoteClient;
use crate::world::World;

/// What a strike did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Struck {
    /// A Blasting Keg's fuse was lit (`charge` went from 0 to the fuse).
    Keg,
    /// The struck block itself was set alight (it is a `FIRE` block now).
    Flame,
}

/// The lighter `item` is for a strike: flint and steel or the Firestarter. A stick is not one
/// (its five-second friction is the campfire's own).
pub fn hand_lighter(item: Option<&Item>) -> Option<Lighter> {
    lighter_of(item).filter(|l| *l != Lighter::Friction)
}

/// Is a Use press a strike? Only a press, with the cursor in play and nothing holding the seat's
/// input (chat, a text field, a modal or a seat's dialog: `GameState::hearth_open_blocked`),
/// whatever Use is bound to (T §11.4, no new bindable action). The same shape as
/// `hearth_ui::use_opens_hearth`.
pub const fn use_strikes(use_pressed: bool, cursor_captured: bool, input_held: bool) -> bool {
    use_pressed && cursor_captured && !input_held
}

/// Would a strike at `cell` take, judged without writing: a keg whose fuse is not burning, or
/// a block a flame can be set on that [`FireSystem::can_ignite`] accepts. The authority asks
/// this before it believes a tool or pays anything, so a refused strike takes and wears nothing.
pub fn would_take(world: &World, fire: &FireSystem, cell: (i32, i32, i32)) -> bool {
    let (x, y, z) = cell;
    let b = world.get_block(x, y, z);
    if b == block::BLASTING_KEG {
        return world.power_device_at(cell).is_none_or(|d| d.kind != crate::power::PowerDeviceKind::BlastingKeg || d.charge == 0);
    }
    crate::tool_uses::flame_sets_alight(b) && fire.can_ignite(world, x, y, z)
}

/// Is a strike at `cell` by `by` refused because the block there spares `by` (T §7.5)? A guest's
/// strike on a player-built block in a place is: for a keg, only when it is another player's (a
/// guest may light a keg of their own, or one nobody placed); for a flammable block, whoever
/// built it. The arms refuse here before anything is paid (a seat sees `TOAST_GUEST`, a joiner
/// gets `NotHere`), and [`strike`] asks it again, so no caller can skip it.
pub fn guest_refused(world: &World, cell: (i32, i32, i32), by: Option<&AuthorKey>) -> bool {
    let b = world.get_block(cell.0, cell.1, cell.2);
    if !crate::places::protect::spares(world, cell, by) {
        return false;
    }
    if b == block::BLASTING_KEG {
        world.author_at(cell.0, cell.1, cell.2) != by
    } else {
        crate::tool_uses::flame_sets_alight(b)
    }
}

/// Light the fuse of the keg at `cell` (it makes the device if there is none, as the electrical
/// paths do). `true` when a fuse was started; a keg whose fuse already burns is not lit again.
/// Detonation is the machine sweep's job (`sim_machines`, `tick_keg_fuses_bounded`).
fn light_keg(world: &mut World, cell: (i32, i32, i32), by: Option<&AuthorKey>) -> bool {
    if world.power_device_at(cell).is_none() {
        world.insert_power_device(
            cell,
            crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::BlastingKeg, crate::meta::Facing::Up),
        );
    }
    match world.power_device_at_mut(cell) {
        Some(d) if d.kind == crate::power::PowerDeviceKind::BlastingKeg && d.charge == 0 => {
            d.charge = crate::power::KEG_FUSE_TICKS;
            // The lighter of this fuse is the striker (T §7.5); no key, no row.
            world.set_lighter(cell, by);
            true
        }
        _ => false,
    }
}

/// Set the block at `cell` itself alight (not the cell in front of it) and relight it: the old
/// block's light goes, the flame's comes. `true` when the fire took. `ignite` is given the
/// striker's key and refuses a block that spares it.
fn set_alight(world: &mut World, fire: &mut FireSystem, registry: &block::BlockRegistry, cell: (i32, i32, i32), tick: u64, by: Option<&AuthorKey>) -> bool {
    let (x, y, z) = cell;
    let old = world.get_block(x, y, z);
    if !fire.ignite(world, x, y, z, tick, by) {
        return false;
    }
    crate::lighting::update_for_block_change(world, cell, old, block::FIRE, registry);
    true
}

/// Strike the block at `cell`: a Blasting Keg's fuse is lit, a flammable block is set alight
/// (a door, trapdoor or fence gate is neither: `tool_uses::flame_sets_alight`). `None` when
/// nothing took: another block, a keg already burning, or the fire cap. The caller has judged
/// reach, play mode and who may touch the cell, and has the lighter.
pub fn strike(
    world: &mut World,
    fire: &mut FireSystem,
    registry: &block::BlockRegistry,
    cell: (i32, i32, i32),
    tick: u64,
    by: Option<&AuthorKey>,
) -> Option<Struck> {
    let b = world.get_block(cell.0, cell.1, cell.2);
    if guest_refused(world, cell, by) {
        return None;
    }
    if b == block::BLASTING_KEG {
        light_keg(world, cell, by).then_some(Struck::Keg)
    } else if crate::tool_uses::flame_sets_alight(b) {
        set_alight(world, fire, registry, cell, tick, by).then_some(Struck::Flame)
    } else {
        None
    }
}

/// A local seat's strike at `cell` with `hand`: the lighter read, claimed and worn is THAT
/// hand's, never the main hotbar slot's by default. Flint and steel wears only when the strike
/// took; the Firestarter never wears. `None` when there is no lighter in `hand` or nothing
/// took; otherwise what took and the tool's wear to report (`GameState::handle_tool_use`).
pub fn strike_by_hand(
    slot: &mut PlayerSlot,
    hand: Hand,
    world: &mut World,
    fire: &mut FireSystem,
    registry: &block::BlockRegistry,
    cell: (i32, i32, i32),
    tick: u64,
    by: Option<&AuthorKey>,
) -> Option<(Struck, Option<crate::inventory::ToolUseInfo>)> {
    let lighter = hand_lighter(slot.held_for_use(hand).map(|s| &s.item))?;
    let struck = strike(world, fire, registry, cell, tick, by)?;
    let wear = if lighter == Lighter::FlintAndSteel { slot.use_tool_for(hand) } else { None };
    Some((struck, wear))
}

/// A joined client's strike, built: what it records (`Asked::Light`, the claimed item and the
/// hand it is in) and sends (`ItemAction::UseBlock` at the cell, the claim of that hand's
/// item). Nothing is predicted.
#[derive(Clone, Debug)]
pub struct StrikeRequest {
    pub asked: Asked,
    pub held: Option<Item>,
    pub hot: usize,
    pub hand: Hand,
    pub action: ItemAction,
}

/// The request a joined client sends for a strike at `cell` with the item in `hand`, whose claim
/// (`PlayerSlot::request_claim`) is `claim`; `None` when nothing goes. A Strict seat sends
/// nothing: a block use is not one of its typed item actions, and a legacy `ItemAction` from it
/// closes its session (`reject_legacy_inventory`, `StrictTeardown::Untyped`). Its keg and flame
/// click does nothing until Strict block uses land (T §15). Nor does an item that is no lighter.
pub fn strike_request(
    remote: Option<&RemoteClient>,
    claim: (usize, Option<Item>, u8, u16, WireItem),
    cell: [i32; 3],
    hand: Hand,
) -> Option<StrikeRequest> {
    if crate::strict_requests::shot_goes_typed(remote) {
        return None;
    }
    let (hot, held, held_kind, held_id, held_full) = claim;
    let lighter = hand_lighter(held.as_ref())?;
    Some(StrikeRequest {
        asked: Asked::Light { cell, lighter },
        held,
        hot,
        hand,
        action: ItemAction::UseBlock { cell, hotbar_slot: hot as u8, held_kind, held_id, held_full },
    })
}
