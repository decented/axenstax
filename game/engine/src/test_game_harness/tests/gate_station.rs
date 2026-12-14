//! A first visit as a rider, never a member of the town. The crossing fixture
//! supplies disposable worlds and replaces the relay and transport with channels.

use super::*;
use crate::block;
use crate::gate_lamp::Look;
use crate::places::state::{FULL, PlaceKey, RungState};
use crate::works::{build, def, plaque, state};
use crate::works_wire::WorkTarget;
use glam::Vec3;

const TOWN: PlaceKey = PlaceKey::new(1, -2);
const STONE: Cell = (19, 120, -30);

/// Stand the actual three stage Plans, with their doors, in a fresh town.
/// The fixture supplies the building work, raising record and the town's life.
fn station(w: &mut crate::world::World) -> Cell {
    w.pace = 2;
    w.village_anchors.clear();
    w.places = Default::default();
    for x in 12..=29 {
        for z in -38..=-24 {
            w.set_block(x, 119, z, block::STONE);
            for y in 120..=141 {
                w.set_block(x, y, z, block::AIR);
            }
        }
    }
    let hearth = (25, 120, -25);
    w.set_block(hearth.0, hearth.1, hearth.2, block::HEARTH);
    w.places
        .found_hearth(TOWN, Some(crate::authorship::AuthorKey::Local(0)), hearth, 0)
        .unwrap();
    let town = w.places.places.get_mut(&TOWN).unwrap();
    town.rungs.fill(RungState {
        progress: FULL,
        plentiful: true,
    });
    town.life = 800;
    town.life_known = true;
    town.was_alive = true;
    let mut row = state::SavedWork::chosen(def::STATION, TOWN, town.incarnation, STONE, 0, 0);
    let work = def::work(def::STATION).unwrap();
    for stage in 0..work.stages.len() {
        row.stage = stage as u8;
        for ((x, y, z), block) in build::build_cells(work, &row).unwrap().2 {
            w.set_block(x, y, z, block);
        }
    }
    row.size = state::SIZE_FULL;
    row.finished_day = Some(9);
    row.raisings = vec![(9, row.size)];
    let plaque = plaque::plaque_cell(&row).unwrap();
    w.works.pick(row).unwrap();
    w.set_block(STONE.0, STONE.1, STONE.2, block::WORK_STONE);
    w.set_block(plaque.0, plaque.1, plaque.2, block::WORK_PLAQUE);
    build::reindex(w);
    plaque
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas and the signed fixture run serially"]
fn game_harness_station_first_visitor_boards_a_second_line_from_the_lamp() {
    let mut h = at_home("station-visitor");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host) = start_lent("station-visitor-far");
    hs.server.players[0].verified_pubkey = Some(persona_of(OTHER));
    let book = [contact(RIDER, Tier::Kin), contact(THIRD, Tier::Kin), contact(ONWARD, Tier::Kin)];
    push(&mut hs, &book, known());
    let first = build_arch(&mut host.world, (9, 120, -13));
    set_line(&mut host.world, first, THIRD, &book);
    let plaque = station(&mut host.world);
    let second = build_arch(&mut host.world, (30, 120, -13));
    set_line(&mut host.world, second, RIDER, &book);
    let signal = gates::lamp_cells(&host.world, second)[0];
    // From the reading spot walk straight through the hall's east door,
    // round the track end and up behind the parked cart.
    for x in 19..30 {
        assert_eq!(host.world.get_block(x, 119, -29), block::STONE);
        assert!((120..=121).all(|y| host.world.get_block(x, y, -29) == block::AIR));
    }
    assert_eq!(gates::working_arch(&host.world).unwrap().0, first);
    assert!(gates::is_working(&host.world, second));
    let slot = cross_to_far(&mut h, &hub, &mut hs, &mut host, second, 0x54);
    let cart = hs.server.players[slot].riding.unwrap();
    let start = (30, 120, -29);
    for _ in 0..400 {
        step(&mut h, Some((&mut hs, &mut host)));
        if host.ecs.get::<&crate::cart::CartData>(cart).unwrap().speed <= 0.0 {
            break;
        }
    }
    assert_eq!(host.ecs.get::<&crate::cart::CartData>(cart).unwrap().cell, start);

    // Position shortcuts only. The server dismounts the arrival and stands
    // the rider between the plaque and stone. Both Use presses are real.
    let at = Vec3::new(19.5, 120.0, -28.5);
    let server = &mut hs.server;
    server.players[slot].dismount(&mut host.ecs, &host.world, &server.registry);
    server.players[slot].player.pos = at;
    until(
        &mut h,
        Some((&mut hs, &mut host)),
        "inside the Station with the signal in view",
        |s| {
            s.players[0].riding.is_none()
                && s.players[0].player.pos.distance(at) < 0.25
                && s.world.get_block(plaque.0, plaque.1, plaque.2) == block::WORK_PLAQUE
                && s.renderer.gate_lamps(0).contains(&(signal, Look::Green))
        },
    );
    let (_, place) =
        h.hg.state
            .remote_client
            .as_ref()
            .unwrap()
            .remote_places()
            .view(TOWN)
            .expect("the town is in view");
    assert!(!place.you_are_member);
    let empty = (0..9)
        .find(|&i| h.hg.state.players[0].inventory.hotbar_slot(i).is_none())
        .expect("one empty slot");
    h.hg.state.players[0].hotbar_slot = empty;
    for (target, bearing) in [
        (WorkTarget::Stone(STONE.into()), "right"),
        (WorkTarget::Plaque(plaque.into()), "left"),
    ] {
        let [x, y, z] = target.cell();
        aim_at(&mut h.hg, Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5));
        right_click(&mut h.hg);
        for _ in 0..6 {
            step(&mut h, Some((&mut hs, &mut host)));
        }
        assert_eq!(h.hg.state.players[0].open_joined_work, Some(target));
        let cue = format!("12 blocks to your {bearing}");
        let seen = painted_until(&mut h.hg.state, &["Boarding", &cue, "Done"]);
        for words in ["Boarding", "4 extra lines", &cue, "empty hand", "Done"] {
            assert!(seen.iter().any(|t| t.contains(words)), "missing {words} in {seen:?}");
        }
        assert!(!seen.iter().any(|t| t.contains("npub1") || t.contains("Choose The Station")));

        if matches!(target, WorkTarget::Plaque(_)) {
            // Repoint it while the window is open. A rider must not
            // retain directions to the old signal or get the new name.
            set_line(&mut host.world, second, ONWARD, &book);
            until(&mut h, Some((&mut hs, &mut host)), "the rider's signal changes", |s| {
                s.renderer.gate_lamps(0).contains(&(signal, Look::Red))
            });
            let seen = painted_until(&mut h.hg.state, &["Look for a green Signal Lamp"]);
            assert!(seen.iter().any(|t| t.contains("Look for a green Signal Lamp")));
            assert!(!seen.iter().any(|t| t.contains("blocks to your") || t.contains("npub1")));
            set_line(&mut host.world, second, RIDER, &book);
            until(&mut h, Some((&mut hs, &mut host)), "the signal is back", |s| {
                s.renderer.gate_lamps(0).contains(&(signal, Look::Green))
            });
            assert!(painted_until(&mut h.hg.state, &[&cue]).iter().any(|t| t.contains(&cue)));
        }
        h.hg.frames(3);
        click(&mut h.hg.state, "Done");
        assert!(h.hg.state.players[0].open_joined_work.is_none());
    }

    // Stand two blocks behind the cart, facing the arch. From here no
    // fixture dispatch, mount or travel request substitutes for Use.
    let at = Vec3::new(30.5, 120.0, -30.5);
    hs.server.players[slot].player.pos = at;
    until(&mut h, Some((&mut hs, &mut host)), "the parked arrival is available", |s| {
        s.players[0].player.pos.distance(at) < 0.25 && s.remote_mobs.parked_cart_at(start).is_some()
    });
    aim_at(&mut h.hg, Vec3::new(30.5, 120.05, -28.5));
    step(&mut h, Some((&mut hs, &mut host)));
    right_click(&mut h.hg);
    for _ in 0..12 {
        step(&mut h, Some((&mut hs, &mut host)));
        if hs.server.players[slot].riding.is_some() {
            break;
        }
    }
    assert_eq!(hs.server.players[slot].riding, Some(cart), "Use boarded the original parked cart");
    until(&mut h, Some((&mut hs, &mut host)), "the extra line carries its rider home", |s| {
        matches!(s.mode, GameMode::Playing) && s.remote_client.is_none() && s.world_name.starts_with("gate-home-")
    });
    reopened_home_locally(&h, "the Station's extra line");
    finish();
}
