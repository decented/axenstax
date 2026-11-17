//! Tier 3 S2 step B1 — hand lighting (T §7.5): flint and steel and the Magnesium Firestarter
//! light a Blasting Keg's fuse and set a flammable block alight, in the hand that was chosen,
//! for a Mirror joiner (a request served by `HostedServer::serve_strike`) and for a local seat
//! (the arms in `game_loop`, whose rule is `hand_strike::strike_by_hand`), standalone and on a
//! lending host.
//!
//! The joiner half drives a REAL `HostedServer` through the C3b-2 rig (`block_use::Rig`): a
//! joiner whose client half is the real window, claims and outcome application, sending the
//! request `hand_strike::strike_request` builds (what `GameState::send_strike` sends). The local
//! half drives `strike_by_hand` on a `PlayerSlot` and a world, and the chosen hand through
//! `hands::use_hand`, the pieces the arms are made of; the arms themselves are run, standalone
//! and `--solo-hosted`, by the HeadlessGame test `game_harness_a_seat_lights_a_keg_and_a_plank_by_hand`.
//! Step B1 is the world before any Place is founded (pace 0): nothing is spared yet, so a strike
//! always takes.

use crate::block;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::hands::{use_hand, Hand, UseTarget};
use crate::item::{Item, ItemStack, MaterialId};
use crate::item_actions::ItemNote;
use crate::joiner_actions::Pending;
use crate::player_slot::PlayerSlot;
use crate::protocol::{self, ItemActionOutcomePacket};
use crate::transport::ClientTransport;

use super::block_use::{accepted, mat, refused, Client, Rig};

fn pickaxe() -> Item {
    Item::Tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Iron))
}

fn flint() -> Item {
    Item::Tool(Tool::new(ToolType::FlintAndSteel, ToolMaterial::Iron))
}

fn fresh_flint() -> u16 {
    Tool::new(ToolType::FlintAndSteel, ToolMaterial::Iron).durability
}

/// The durability of the flint and steel in `cell`, if it holds one.
fn flint_in(cell: Option<&ItemStack>) -> Option<u16> {
    match cell.map(|s| &s.item) {
        Some(Item::Tool(t)) if t.tool_type == ToolType::FlintAndSteel => Some(t.durability),
        _ => None,
    }
}

impl Client {
    /// `GameState::send_strike`: the request `hand_strike::strike_request` builds for the item in
    /// `hand` (the off-hand's own, or hotbar slot `hot`'s), claimed, recorded and sent as
    /// `send_use_request` does. `false` when nothing is built or the claim stops it.
    fn strike(&mut self, cell: [i32; 3], hand: Hand, hot: usize) -> bool {
        let held = match hand {
            Hand::Main => self.inv.hotbar_slot(hot),
            Hand::Off => self.offhand.as_ref(),
        }
        .map(|s| s.item.clone());
        let (kind, id) = held.as_ref().map_or(protocol::ItemRef::Empty.to_wire(), |i| crate::inventory::item_to_ref(i).to_wire());
        let full = held.as_ref().map_or(protocol::WireItem::None, crate::inventory::item_to_wire_full);
        let Some(req) = crate::hand_strike::strike_request(None, (hot, held, kind, id, full), cell, hand) else { return false };
        if !self.actions.can_afford(&self.inv, &self.ui, &self.offhand, req.asked, req.held.as_ref()) {
            return false;
        }
        let seq = self.actions.record(
            Pending { kind: req.asked, mob: None, hotbar_slot: req.hot, held: req.held, hand: req.hand },
            self.input_seq + 1,
        );
        let pkt = protocol::ItemActionPacket { seq, action: req.action, events_applied: self.events, hand: req.hand };
        self.transport.send_to_server(&protocol::serialize_packet(protocol::PacketType::ItemAction, &pkt));
        true
    }
}

impl Rig {
    /// Joiner `0` strikes `cell` with the item in `hand`; the server answers once and the window
    /// events land on both sides.
    fn strike(&mut self, cell: [i32; 3], hand: Hand) -> ItemActionOutcomePacket {
        let before = self.cs[0].outcomes.len();
        assert!(self.cs[0].strike(cell, hand, 0), "a strike request was sent");
        self.ticks(3);
        assert_eq!(self.cs[0].outcomes.len(), before + 1, "answered once");
        self.cs[0].last().clone()
    }

    /// The fuse of the keg at `cell` in the world the server simulates (0 when it is not burning).
    fn fuse(&mut self, cell: [i32; 3]) -> u32 {
        self.world().power_device_at((cell[0], cell[1], cell[2])).map_or(0, |d| d.charge)
    }

    /// Fire cells the authority's fire system holds: a `FIRE` block it does not know would be an
    /// orphan that never burns out.
    fn fires(&self) -> usize {
        match self.host.as_ref() {
            Some(h) => h.fire.active(),
            None => self.hs.server.fire.active(),
        }
    }

    fn off_hand_flint(&self) -> (Option<u16>, Option<u16>) {
        let sp = &self.hs.server.players[self.cs[0].slot];
        (flint_in(self.cs[0].offhand.as_ref()), flint_in(sp.offhand.as_ref()))
    }
}

// ─── A Mirror joiner ───────────────────────────────────────────────────────

/// Both lighters in the OFF-hand with a non-lighter in the main hand: the strike is sent, served
/// and claimed, and flint and steel is worn from the off-hand (on the joiner's window and on the
/// server's copy, in lockstep) while the pickaxe in the main hand is untouched; the Firestarter
/// never wears. Removing `serve_strike` makes the keg a refused `NotThatBlock`.
#[test]
fn a_mirror_joiner_strikes_with_a_lighter_in_the_off_hand() {
    let mut rig = Rig::dedicated("strike-off-hand", 1);
    rig.give(0, 0, pickaxe(), 1);
    rig.give_offhand(0, flint(), 1);
    let main_before = rig.cs[0].inv.slot(0).cloned();

    // Flint and steel from the off-hand lights a keg's fuse and wears there.
    let keg = rig.place(2, block::BLASTING_KEG);
    let out = rig.strike(keg, Hand::Off);
    accepted(&out, 0);
    assert!(out.wear_held, "flint and steel wears when the strike took");
    assert_eq!(rig.off_hand_flint(), (Some(fresh_flint() - 1), Some(fresh_flint() - 1)), "worn from the off-hand, on both copies");
    assert_eq!(rig.cs[0].inv.slot(0).cloned(), main_before, "the main hand's pickaxe is untouched");
    let fuse = rig.fuse(keg);
    assert!(fuse > 0 && fuse <= crate::power::KEG_FUSE_TICKS, "the fuse burns: {fuse}");
    rig.ticks(10);
    assert!(rig.fuse(keg) < fuse, "and counts down on the authority");
    assert_eq!(rig.world().get_block(keg[0], keg[1], keg[2]), block::BLASTING_KEG, "the keg stands until the fuse runs out");
    rig.assert_lockstep(0, "flint from the off-hand");

    // The Firestarter from the off-hand sets a plank alight and never wears.
    rig.give_offhand(0, mat(MaterialId::MagnesiumFirestarter), 1);
    let plank = rig.place(-2, block::OAK_PLANKS);
    let out = rig.strike(plank, Hand::Off);
    accepted(&out, 0);
    assert!(!out.wear_held, "the Firestarter never wears");
    assert_eq!(rig.world().get_block(plank[0], plank[1], plank[2]), block::FIRE, "the struck plank itself burns");
    assert_eq!(rig.fires(), 1, "the authority's fire system holds the flame");
    assert_eq!(rig.cs[0].offhand, Some(ItemStack::new_material(MaterialId::MagnesiumFirestarter, 1)), "kept");
    rig.ticks(2);
    assert_eq!(rig.cs[0].world.get_block(plank[0], plank[1], plank[2]), block::FIRE, "and the joiner is told: a block change");
    rig.assert_lockstep(0, "the Firestarter from the off-hand");
}

/// A world with no Place (pace 0): a Mirror joiner's strike starts a keg's fuse and burns a plank,
/// from the main hand too. A strike out of reach is refused with `NotHere` and nothing is worn; so
/// is a keg whose fuse already burns, and a lighter the claim does not name.
#[test]
fn a_mirror_joiners_strike_lights_a_keg_and_burns_a_plank_and_out_of_reach_is_refused() {
    let mut rig = Rig::dedicated("strike-main", 1);
    assert_eq!(rig.hs.server.world.pace, 0, "pace 0: no Place, nothing is spared yet");
    rig.give(0, 0, flint(), 1);
    let keg = rig.place(2, block::BLASTING_KEG);
    accepted(&rig.strike(keg, Hand::Main), 0);
    assert!(rig.fuse(keg) > 0, "the fuse burns");
    assert_eq!(rig.cs[0].inv.slot(0).and_then(|s| flint_in(Some(s))), Some(fresh_flint() - 1));

    // A keg already burning takes no second strike: refused, nothing worn.
    let out = rig.strike(keg, Hand::Main);
    refused(&out, ItemNote::NotHere);
    assert_eq!(rig.cs[0].inv.slot(0).and_then(|s| flint_in(Some(s))), Some(fresh_flint() - 1), "not worn again");

    let plank = rig.place(-2, block::OAK_PLANKS);
    let out = rig.strike(plank, Hand::Main);
    accepted(&out, 0);
    assert!(out.wear_held);
    assert_eq!(rig.world().get_block(plank[0], plank[1], plank[2]), block::FIRE, "the plank burns");
    assert_eq!(rig.fires(), 1);
    assert_eq!(rig.cs[0].inv.slot(0).and_then(|s| flint_in(Some(s))), Some(fresh_flint() - 2));

    // Out of reach: refused with NotHere; nothing lit, nothing worn.
    let far_keg = rig.place(14, block::BLASTING_KEG);
    let far_plank = rig.place(-14, block::OAK_PLANKS);
    for cell in [far_keg, far_plank] {
        let out = rig.strike(cell, Hand::Main);
        refused(&out, ItemNote::NotHere);
    }
    assert_eq!(rig.fuse(far_keg), 0, "the far keg is not lit");
    assert_eq!(rig.world().get_block(far_plank[0], far_plank[1], far_plank[2]), block::OAK_PLANKS, "the far plank stands");
    assert_eq!(rig.cs[0].inv.slot(0).and_then(|s| flint_in(Some(s))), Some(fresh_flint() - 2), "nothing worn");
    rig.assert_lockstep(0, "strikes taken and refused");
}

/// A raw `UseBlock` with a lighter at a fence gate (a modified client's: the honest click is the
/// gate's own toggle, which `hosted_server/strike_tests.rs` drives) is refused, the strike does not
/// answer it: nothing burns, nothing is worn, nothing is lit.
#[test]
fn a_raw_strike_request_at_a_fence_gate_is_refused_and_burns_and_wears_nothing() {
    let mut rig = Rig::dedicated("strike-gate", 1);
    rig.give(0, 0, flint(), 1);
    let gate = rig.place(2, block::OAK_FENCE_GATE);
    let out = rig.strike(gate, Hand::Main);
    refused(&out, ItemNote::NotThatBlock);
    assert_eq!(rig.world().get_block(gate[0], gate[1], gate[2]), block::OAK_FENCE_GATE, "nothing burns");
    assert_eq!(rig.fires(), 0);
    assert_eq!(rig.cs[0].inv.slot(0).and_then(|s| flint_in(Some(s))), Some(fresh_flint()), "and nothing is worn");
    assert_eq!(rig.cs[0].wore, 0);
    rig.assert_lockstep(0, "a lighter at a gate");
}

/// A modified client claims a lighter its window does not hold, at kegs in reach: each claim is
/// believed only within the joiner's bound (64 deep, 4 a second), and past it the strike is
/// refused with `NotHere` (T §7.5: every refused strike answers so), takes and wears nothing and
/// lights nothing. Both lighters.
#[test]
fn a_strike_past_the_believed_tool_bound_answers_not_here_and_lights_nothing() {
    for lighter in [flint(), mat(MaterialId::MagnesiumFirestarter)] {
        let mut rig = Rig::dedicated("strike-believed", 1);
        let c = [rig.at.x.floor() as i32, rig.at.y as i32, rig.at.z.floor() as i32];
        let mut kegs = Vec::new();
        for y in 0..3 {
            for dx in -3..=3 {
                for dz in -3..=3 {
                    if (dx, dz) != (0, 0) && kegs.len() < 80 {
                        kegs.push([c[0] + dx, c[1] + y, c[2] + dz]);
                    }
                }
            }
        }
        for &cell in &kegs {
            rig.set(cell, block::BLASTING_KEG);
        }
        for (n, &cell) in kegs.iter().enumerate() {
            rig.cs[0].use_raw(3_000 + n as u32, cell, 0, &lighter);
        }
        for _ in 0..30 {
            rig.tick();
            if rig.cs[0].outcomes.len() == kegs.len() {
                break;
            }
        }
        assert_eq!(rig.cs[0].outcomes.len(), kegs.len(), "every strike answered ({lighter:?})");
        let taken = rig.cs[0].outcomes.iter().filter(|o| o.accepted).count();
        assert!(taken >= 64, "the bound's depth is believed: {taken} ({lighter:?})");
        let no: Vec<_> = rig.cs[0].outcomes.iter().filter(|o| !o.accepted).cloned().collect();
        assert!(!no.is_empty(), "past the bound, refused ({lighter:?})");
        for out in &no {
            refused(out, ItemNote::NotHere);
        }
        let lit = kegs.iter().filter(|c| rig.fuse(**c) > 0).count();
        assert_eq!(lit, taken, "only a believed strike lit a fuse ({lighter:?})");
    }
}

// ─── A local seat, standalone and on a lending host ────────────────────────

/// A seat with a pickaxe in the main hand and `off` in the off-hand.
fn seat_with(off: Item) -> PlayerSlot {
    let mut seat = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
    seat.hotbar_slot = 0;
    seat.inventory.set_slot(0, Some(ItemStack { item: pickaxe(), count: 1 }));
    seat.offhand = Some(ItemStack { item: off, count: 1 });
    seat
}

/// The hand the click goes to when `target` is aimed at: the hand rule's answer, as the arms get it.
fn chosen_hand(seat: &PlayerSlot, target: block::BlockId) -> Hand {
    let (main, off) = seat.hands_items();
    use_hand(main, off, &UseTarget { block: Some(target), ..Default::default() })
}

/// The hand chooser sends the click to a lighter in the off-hand when the main hand's item has no
/// use for a keg or a flammable block, and keeps a door, trapdoor and fence gate for their own Use.
#[test]
fn the_hand_rule_gives_a_keg_or_a_flammable_block_to_a_lighter_in_the_off_hand() {
    for off in [flint(), mat(MaterialId::MagnesiumFirestarter)] {
        let seat = seat_with(off.clone());
        for target in [block::BLASTING_KEG, block::OAK_PLANKS, block::OAK_LOG, block::OAK_LEAVES] {
            assert_eq!(chosen_hand(&seat, target), Hand::Off, "{off:?} at {target}");
        }
        // A pickaxe has no use for a plank, a gate or a keg: the main hand keeps what it does not
        // use, so a gate's click is the toggle's (the arm does not read the hand).
        assert_eq!(chosen_hand(&seat, block::OAK_FENCE_GATE), Hand::Main, "{off:?} at a fence gate");
    }
}

/// A local seat strikes with a lighter in the OFF-hand (the hand chosen above): both lighter types,
/// on a keg and on a flammable block, in a standalone world and in a lending host's world (the host
/// seat's arms write the host's own world and fire system, which the lent authority then simulates:
/// the fuse counts down and the flame is registered there). Flint and steel wears from the off-hand
/// only when the strike took; the Firestarter never wears; the pickaxe is never touched.
#[test]
fn a_lent_host_seat_strikes_with_a_lighter_in_the_off_hand() {
    for lent in [false, true] {
        let label = if lent { "a lending host's seat" } else { "a standalone seat" };
        for off in [flint(), mat(MaterialId::MagnesiumFirestarter)] {
            let mut rig = if lent { Rig::lent("seat-strike", 1) } else { Rig::dedicated("seat-strike", 1) };
            let tick = rig.hs.server.tick_counter;
            let registry = block::BlockRegistry::new();
            let mut seat = seat_with(off.clone());
            let wears = matches!(off, Item::Tool(_));
            let keg = rig.place(2, block::BLASTING_KEG);
            let plank = rig.place(-2, block::OAK_PLANKS);

            let hand = chosen_hand(&seat, block::BLASTING_KEG);
            assert_eq!(hand, Hand::Off);
            let (world, fire) = match rig.host.as_mut() {
                Some(h) => (&mut h.world, &mut h.fire),
                None => (&mut rig.hs.server.world, &mut rig.hs.server.fire),
            };
            let (keg_at, plank_at) = ((keg[0], keg[1], keg[2]), (plank[0], plank[1], plank[2]));
            let (struck, keg_wear) = crate::hand_strike::strike_by_hand(&mut seat, hand, world, fire, &registry, keg_at, tick, None)
                .unwrap_or_else(|| panic!("{label}: the keg takes the strike ({off:?})"));
            assert_eq!(struck, crate::hand_strike::Struck::Keg);
            // A keg already burning takes no second strike and costs nothing.
            assert!(
                crate::hand_strike::strike_by_hand(&mut seat, hand, world, fire, &registry, keg_at, tick, None).is_none(),
                "{label}: a burning keg is not struck again"
            );
            let (struck, plank_wear) = crate::hand_strike::strike_by_hand(&mut seat, hand, world, fire, &registry, plank_at, tick, None)
                .unwrap_or_else(|| panic!("{label}: the plank takes the strike ({off:?})"));
            assert_eq!(struck, crate::hand_strike::Struck::Flame);
            assert_eq!((keg_wear.is_some(), plank_wear.is_some()), (wears, wears), "{label}: only flint and steel wears, once per strike that took");
            if wears {
                assert_eq!(flint_in(seat.offhand.as_ref()), Some(fresh_flint() - 2), "{label}: worn from the off-hand, twice");
            } else {
                assert_eq!(seat.offhand.as_ref().map(|s| &s.item), Some(&off), "{label}: the Firestarter is kept whole");
            }
            assert_eq!(seat.inventory.slot(0).map(|s| &s.item), Some(&pickaxe()), "{label}: the main hand is untouched");
            assert_eq!(rig.world().get_block(plank[0], plank[1], plank[2]), block::FIRE, "{label}: the struck block itself burns");
            assert_eq!(rig.fires(), 1, "{label}: the authority's fire system holds it");
            let fuse = rig.fuse(keg);
            assert_eq!(fuse, crate::power::KEG_FUSE_TICKS, "{label}: the fuse is lit");
            rig.ticks(10);
            assert!(rig.fuse(keg) < fuse, "{label}: the authority counts the fuse down");
        }
        // Nothing but a lighter strikes: a stick in the off-hand is the campfire's friction.
        let mut rig = if lent { Rig::lent("seat-stick", 1) } else { Rig::dedicated("seat-stick", 1) };
        let mut stick = seat_with(mat(MaterialId::Stick));
        let keg = rig.place(3, block::BLASTING_KEG);
        let (world, fire) = match rig.host.as_mut() {
            Some(h) => (&mut h.world, &mut h.fire),
            None => (&mut rig.hs.server.world, &mut rig.hs.server.fire),
        };
        let registry = block::BlockRegistry::new();
        assert!(crate::hand_strike::strike_by_hand(&mut stick, Hand::Off, world, fire, &registry, (keg[0], keg[1], keg[2]), 0, None).is_none());
    }
}

/// A door, trapdoor or fence gate is not struck, locally: the strike does nothing to one (the arm
/// is not reached; the toggle arm keeps the click), and a log, leaves and a slab are.
#[test]
fn a_local_strike_sets_nothing_alight_on_a_gate_a_door_or_a_trapdoor() {
    let mut world = crate::world::World::new();
    let mut fire = crate::fire::FireSystem::new();
    let registry = block::BlockRegistry::new();
    let mut seat = seat_with(flint());
    for (n, b) in [block::OAK_FENCE_GATE, block::OAK_DOOR, block::OAK_TRAPDOOR].into_iter().enumerate() {
        let cell = (n as i32, 64, 0);
        world.set_block(cell.0, cell.1, cell.2, b);
        assert!(crate::hand_strike::strike_by_hand(&mut seat, Hand::Off, &mut world, &mut fire, &registry, cell, 0, None).is_none(), "block {b}");
        assert_eq!(world.get_block(cell.0, cell.1, cell.2), b, "nothing burns");
    }
    assert_eq!(fire.active(), 0);
    assert_eq!(flint_in(seat.offhand.as_ref()), Some(fresh_flint()), "and nothing is worn");
    for (n, b) in [block::OAK_LOG, block::OAK_LEAVES, block::OAK_PLANKS].into_iter().enumerate() {
        let cell = (n as i32, 66, 0);
        world.set_block(cell.0, cell.1, cell.2, b);
        let struck = crate::hand_strike::strike_by_hand(&mut seat, Hand::Off, &mut world, &mut fire, &registry, cell, 0, None);
        assert!(matches!(struck, Some((crate::hand_strike::Struck::Flame, _))), "block {b}");
        assert_eq!(world.get_block(cell.0, cell.1, cell.2), block::FIRE);
    }
}
