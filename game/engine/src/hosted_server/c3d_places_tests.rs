//! Tier 3 S1 step 3 — the Hearth for a Strict seat, on a REAL `RemoteClient` joined to a Strict
//! `HostedServer` (the `c3d_client_edit_tests` rig). A refused Hearth is a typed edit that
//! `serve_strict_edit` refuses through `validate_block_edit`: a stale-world refusal and one
//! whole-window correction, with neither a block nor a Place left behind. The same authority
//! function as the Mirror half (`test_integration/places_joined.rs`) decides.
use super::c3d_client_edit_tests::{joined, Joined, CELLS};
use crate::action_identity::ActionFate;
use crate::authorship::AuthorKey;
use crate::block::{AIR, HEARTH};
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::{Item, ItemStack};
use crate::places::state::PlaceKey;

fn fate(j: &Joined, action: crate::action_identity::ActionHeader) -> Option<ActionFate> {
    j.sp().action_results.as_ref().expect("a joined result history").peek(action).map(|r| r.fate)
}

fn key_of(cell: [i32; 3]) -> PlaceKey {
    PlaceKey::new(cell[0].div_euclid(16), cell[2].div_euclid(16))
}

/// A Strict joiner (a guest unless `verified`) holding a Hearth and a pickaxe, in a Survival world with a pace.
fn strict(tag: &str, verified: Option<[u8; 32]>) -> Joined {
    let pick = Tool::new(ToolType::Pickaxe, ToolMaterial::Stone);
    let mut j = joined(
        tag,
        &[(0, ItemStack::new_block(HEARTH, 2)), (1, ItemStack { item: Item::Tool(pick), count: 1 })],
        true,
    );
    j.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    j.hs.server.world.pace = 2;
    j.hs.server.players[j.i].verified_pubkey = verified;
    j
}

#[test]
fn a_strict_keyless_joiners_hearth_is_refused_corrected_and_founds_nothing() {
    let cell = CELLS[0];
    let mut j = strict("keyless", None);
    j.place(cell, 0);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "a keyless founding is refused");
    assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (1, 0), "a stale-world refusal, not a rule one");
    j.assert_honest("a keyless Hearth");
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), AIR, "no block on the server");
    assert_eq!(j.world.get_block(cell[0], cell[1], cell[2]), AIR, "the client's guess is undone");
    assert!(j.hs.server.world.places.places.is_empty(), "and no Place");
    assert_eq!(j.held(&Item::Block(HEARTH)), 2, "nothing was taken");
}

#[test]
fn a_strict_verified_joiner_founds_a_place_and_a_guest_cannot_break_it() {
    let cell = CELLS[0];
    let secret = [0x51; 32];
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&secret).unwrap()).public_key().to_bytes();
    let mut j = strict("founds", Some(pk));
    j.place(cell, 0);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted));
    j.assert_honest("a verified founding");
    let p = &j.hs.server.world.places.places[&key_of(cell)];
    assert_eq!(p.founder, Some(AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&pk))));
    assert_eq!(p.hearth, Some((cell[0], cell[1], cell[2])));
    // The same seat, as the founder, may break it; first swap its key for a stranger's: now a guest.
    j.hs.server.players[j.i].verified_pubkey = Some([0x52; 32]);
    j.harvest(cell, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "a guest's break is refused");
    assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (1, 0), "a stale-world refusal, not a rule one");
    j.assert_honest("a refused break");
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), HEARTH, "the Hearth stands on the server");
    assert_eq!(j.world.get_block(cell[0], cell[1], cell[2]), HEARTH, "and the client's guess is put back");
    assert!(!j.hs.server.world.places.places[&key_of(cell)].removed());
    // Back as the founder: the break goes through and takes the Place with it.
    j.hs.server.players[j.i].verified_pubkey = Some(pk);
    j.harvest(cell, 1);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "the founder may");
    j.assert_honest("the founder's break");
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), AIR);
    assert!(j.hs.server.world.places.places[&key_of(cell)].removed());
}

/// Review fix (a): a lending host switched to Creative reaches a Strict joiner through the Hearth
/// gate's mode (`hearth_creative`, the host-written flag), and Strict's classifier gets the same
/// one: the placement takes the existing Creative refusal, a rule refusal with no item taken, even
/// though the server's own `play_mode` still says Survival.
#[test]
fn a_creative_lending_hosts_strict_joiner_placing_a_hearth_takes_the_creative_refusal_and_no_item() {
    let cell = CELLS[0];
    let secret = [0x53; 32];
    let pk = nostr::Keys::new(nostr::SecretKey::from_slice(&secret).unwrap()).public_key().to_bytes();
    let mut j = strict("lent-creative", Some(pk));
    // The mode a lending host's Hearth gate reads: the host-written flag, not the server's own mode.
    j.hs.host_world = super::HostWorld::Lent;
    j.hs.server.lent = true;
    j.hs.server.world.places.creative = true;
    assert!(!j.hs.server.play_mode.is_creative(), "the server's own mode is still Survival");
    j.place(cell, 0);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "the Creative class is refused");
    assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (0, 1), "a rule refusal");
    j.assert_honest("a Creative lent Hearth");
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), AIR, "no block on the server");
    assert!(j.hs.server.world.places.places.is_empty(), "and no Place");
    assert_eq!(j.held(&Item::Block(HEARTH)), 2, "no item taken");
}

/// Review fix (b): fire over a Hearth is `Protected` and counts as a stale-world refusal (T §7.5);
/// the other `Protected` refusals are untouched (they match only that case).
#[test]
fn a_strict_fire_over_a_hearth_is_a_stale_world_refusal() {
    let cell = CELLS[0];
    let mut j = strict("fire", None);
    // A Hearth stands on the server only: the client's copy is stale (it sees open air), so its
    // typed fire edit is honest and the server's current cell decides.
    j.hs.server.world.set_block(cell[0], cell[1], cell[2], HEARTH);
    j.inv.set_slot(2, Some(ItemStack::new_block(crate::block::FIRE, 1)));
    j.hs.server.players[j.i].inventory.set_slot(2, Some(ItemStack::new_block(crate::block::FIRE, 1)));
    j.place(cell, 2);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Refused), "fire over a Hearth is refused");
    assert_eq!((j.sp().strict_refusals.stale_world, j.sp().strict_refusals.other), (1, 0), "as a stale-world refusal");
    j.assert_honest("fire over a Hearth");
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), HEARTH, "the Hearth stands");
}

/// T §3.1, Strict half of the keyless client rule: a keyless Strict joiner's client does not place
/// a Hearth outside every live Place it was told of (so no typed edit is reserved and nothing is
/// taken), and inside a village Place it was told of it places as anyone does: accepted, an item
/// taken, the Hearth the village's.
#[test]
fn a_strict_keyless_joiner_sets_a_villages_hearth_and_its_client_holds_back_outside_one() {
    use crate::places::state::{Place, PlaceKind};
    use crate::places_client::keyless_hearth_refused;
    let cell = CELLS[0];
    let mut j = strict("keyless-village", None);
    assert!(j.rc.is_keyless());
    for _ in 0..30 { j.pump(); }
    let refused = |j: &Joined| keyless_hearth_refused(j.rc.is_keyless(), j.hs.server.world.pace, j.rc.remote_places(), cell[0], cell[2]);
    assert!(refused(&j), "outside every live Place it was told of: the client places nothing");
    assert_eq!(j.held(&Item::Block(HEARTH)), 2, "and takes nothing");
    let key = key_of(cell);
    j.hs.server.world.places.places.insert(key, Place::new(key, PlaceKind::Village, 1));
    for _ in 0..30 { j.pump(); }
    assert!(!refused(&j), "told of the village: inside a live Place");
    j.place(cell, 0);
    let action = j.newest_header();
    j.hs.tick();
    assert_eq!(fate(&j, action), Some(ActionFate::Accepted), "a village's hearth needs no key");
    j.assert_honest("a keyless village hearth");
    assert_eq!(j.hs.server.world.get_block(cell[0], cell[1], cell[2]), HEARTH);
    assert_eq!(j.hs.server.world.places.places[&key].hearth, Some((cell[0], cell[1], cell[2])));
    assert_eq!(j.held(&Item::Block(HEARTH)), 1, "one taken");
}
