//! Integration test suites that exercise `TestHost` from `test_harness.rs`.
//! Crate-only; `#[cfg(test)] mod test_integration;` in `main.rs`.

pub mod smoke;
mod decoder_fuzz; // 2026-12 security review — a seeded mutation fuzzer over every decoder of outside bytes.
pub mod handshake;
pub mod mobs;
pub mod spawn_protection;
pub mod blocks;
mod support; // pt1124 — torches and lanterns drop when their support goes: a break, a blast, a chain.
pub mod physics;
pub mod save_load;
mod save_pristine_columns; // Spec 02 §7.5.1 — a save writes the edited columns only; untouched land regenerates.
pub mod villages;
pub mod audits;
pub mod raids;
pub(crate) mod quiet_nights;
pub mod builder;
pub mod salt;
pub mod rubber;
pub mod bounty;
pub mod repair;
pub mod plot;
mod export_import; // Spec "Between Worlds" S0 — an exported world gives no joiner the old owner's claims, and the importer's first signed-in save claims it.
mod authorship; // Living world Tier 2 S2 — who built a block: save, Commons protection, Plan starters.
mod commons_shelf; // Living world Tier 2 S6 — the Commons Shelf: local, hopper, save, recipe and item-list halves.
mod blight; // Living world Tier 2 S8 — blight: joiner, creative and trial gates, save round trip, break.
mod region_people; // Living world Tier 2 S10 — a joiner is told b and u per region it holds: counts, cadence, sent-set, lending host.
mod growth_after_reload; // Living world Tier 2 S4/S8 review: crops grow after a reload at any tick phase.
mod use_record; // Living world Tier 2 S3 — the use record, nights slept and Worn Paths: save, joiner, lending host.
mod plan_builds; // Living world Tier 2 S4 — Plan build counts: completion on every path, save, digest.
mod plan_keep; // Tier 3 S6a — the washed Plan behind every plaque: binding, retiring, the sweep, the lookup.
mod plan_keep_budget; // Tier 3 S6a — the keep's share, applied where a build begins (decision 5).
mod plan_keep_save; // Tier 3 S6a — the keep in a save (WorldSave field 65): capture, restore, migration, asleep, at use.
mod library_shelf; // Spec W §3.7a: who may leave a drawing in a Library, take one down or draw from it, and the shelf in a save.
mod plan_claim; // Tier 3 S11 H2 — "Show this is mine": a claim in a second world, a reused proof, a signed-out capture, a claim before a capture, the cap.
mod folio; // Tier 3 S11 H3b-1 — the folio (captures, gifts, plaque copies) and "Draw from your folio" at a Drafting Table, with no Builder.
mod plan_file_action; // Tier 3 S11 H3b-2 — the Plan file actions checked when they happen: the picker's request, the worker's check, the two limits, a derivative through file and folio, a named copy.
mod refused_marks; // Tier 3 S11 H4 — plans_from_outside and the refused marks at a folio draw, a file open and a plaque (decisions 11, 12).
mod plan_file; // Tier 3 S11 H3a — the `.axeplan` file and the admission path: no text, no title hash, the bounds, marks dropped not refused, parents verified elsewhere.
mod gates; // Tier 3 S12a J1a — the lines (field 68): one working arch, ordinals, the scrubs, a `--no-lend` host, both layouts.
pub(crate) mod gate_join; // Tier 3 S12a J2 — a Gate join at the far host: who is seated (D6) and where they arrive (D7).
mod letters; // Tier 3 S13 — letters at the Gate: a holder may be named by a line and ride in; torn up, refused at once.
mod gate_travel; // Tier 3 S12a J3b-1 — riding a line out and home: the departure check, the Transit, the crossing at Ready.
mod station; // Tier 3 S12b — the Station Work and its gift: more working arches in its place.
mod aqueduct;
mod library; // W §3.7a: the Library, begun only where the world stays on, standing wherever its world is opened, and its shelf's room.
mod gate_trigger; // Tier 3 S12a J3a — the arch's layout as one unit, and the trigger in the cart tick (D11).
pub(crate) mod plan_tables; // Tier 3 S11 — the two Plan tables (fields 66, 67): capture's mark and maker row, Save As, the cap, asleep, digest, export, import, handover.
mod main_merge_save; // main 0.2.42 merged into Tier 3 — main's footer-73 save (63 fields, Cobbled Deepslate) and Tier 3's dev 73 both open; format 78.
mod plan_keep_export; // Tier 3 S6a — the keep at the export funnel: the author preflight, the rewrite, export and import.
mod plan_study; // Two paid copies in one bag, after the plaques are gone.
mod plan_copy; // Tier 3 S6a step F3a — taking a copy by the rule: `plan_copy::quote` and `take_local` (decisions 7 to 9).
mod plan_copy_price; // Tier 3 S6a — what a copy costs at a plaque: `places::copy_is_free` (decision 8).
mod plot_succession; // Living world Tier 2 S5 — joiners' Plots, last seen and succession: claims, protection, pass-on, save.
mod site_board; // Living world Tier 2 S7 — Site Boards: joiner ops, shown lists, reach, surge, break, save.
pub mod market_hub;
pub mod auction;
pub mod bazaar;
pub mod avatars;
pub mod skins;
pub mod scenario;
mod grey_quarry; // Living world S4: the Grey Quarry, from arena to end card, without a window.
mod place_trials; // Trials audit P2-3/P2-4: First Hearth and the act-two Place trials, played to the end.
pub mod play_mode;
pub mod third_person;
pub mod rail_freight;
pub mod server_card;
pub mod power;
pub mod electricity;
pub mod electricity_sources;
pub mod explosives;
pub mod death_drops;
mod sim_death;
pub mod late_join;
pub mod entity_mirror; // MP-D2a — joiners see and are hurt by the server's mobs.
pub mod joiners_act; // MP-D2b — joiners attack, interact with and kill the server's mobs.
pub mod joiner_inventory; // C1 — the server yields joiners' breaks and shadows their inventory.
pub mod use_edits; // C3c-1 — a joiner's block-edit uses are mirrored on the server's copy of its inventory.
pub mod joiner_hunger; // C2a — the server runs joiners' hunger, eating and sleep.
pub mod joiner_craft_drop; // C2b — the server mirrors joiners' crafts and spawns their Q-drops.
pub mod window_ops; // C3a-2a — the server mirrors a joiner's inventory window, click for click.
pub mod shared_containers; // C3b-1 — shared chests, dispensers and furnaces for joiners.
pub mod feast; // Living world S3 — the Feast and Commons through the real HostedServer.
pub mod block_use; // C3b-2 — composters, drying racks, campfires, item frames and hives for joiners.
pub mod use_requests; // C3c-2 — a joiner's bow, slingshot, carts, fishing and campfire lighting run on the server.
mod hand_strike; // Tier 3 S2 B1 — hand lighting: a Mirror joiner's strike on the authority and a local seat's rule, both hands.
pub mod joiner_refusals; // C3c-3r — joiners are refused the Plan and economy actions the server cannot mirror yet.
pub mod attachments; // C3c-3b — face attachments live in the server's world; joiners paint, lay paper and peel by request.
pub mod riding; // MP-D2c-1 — riding runs on the server: joiners ride steeds and carts, steered per tick.
pub mod state_budget; // T1-5 — bounded server→client StateUpdates.
pub mod joiner_authority;
mod access_revocation; // A policy change reaches players already in the world.
// D1 — a host lends its world to its server: one world, one sim.
pub mod lent_world;
// Tier 3 S6b-1 (B7) — a joined seat's Plan read and take on a lent world.
#[cfg(not(target_arch = "wasm32"))]
mod plan_copy_lent;
#[cfg(not(target_arch = "wasm32"))]
mod handover_live;
#[cfg(not(target_arch = "wasm32"))]
mod handover_component;
mod handover_game;
#[cfg(not(target_arch = "wasm32"))]
mod handover_chain;
#[cfg(not(target_arch = "wasm32"))]
mod handover_carry_fixture;
pub mod audit_cross_wave;
pub mod trials_lint;
pub(crate) mod dressed_arenas; // Trials P2-1: arenas on a pad in real scenery, proven on their pinned seeds.
mod arena_seed_scan; // Trials P2-1: the seed search the pinned seeds came from (ignored).
mod trials_machines; // Trials audit P1-8: the machine trials' arenas against the rules they teach.
pub mod packaging_copy_lint;
pub mod weather;
mod clock_authority; // D4 slice 2 — clock + weather owned by the server on a lent world.
mod weather_command; // `/weather` on a lent world: written through the authority, held across its phase.
pub mod chat;
pub mod block_machines; // T1-3 — dedicated server ticks the block machines.
// W2 survival basics — server-side fall damage + drowning for remote players.
pub mod survival;
// T2-9 — worldgen golden hash + determinism (WORLDGEN_VERSION).
pub mod worldgen_golden;
pub mod worldgen_v3_golden;
pub mod worldgen_v4_golden;
// T2-9 — a joiner builds the host's world (seed + rules + spawn) from JoinAccept.
pub mod join_world;
// MP-A3 — server-side projectiles reach joiners; a dead joiner stays dead.
pub mod server_projectiles;
pub mod joiner_death;
mod death_window;
mod death_boundaries;
// MP step 1 — a joiner's one position: server-simulated, predicted + reconciled.
pub mod position_truth;
// Phase B1 — the dedicated server streams columns around every player.
pub mod server_streaming;
// Phase B2a — the server pushes chunks to joiners; joiners take them in.
pub mod chunk_push;

// Online play by contact — the rendezvous end to end over an in-memory relay.
#[cfg(not(target_arch = "wasm32"))]
pub mod online_play;

// Red line 2 — no AxeNStax-operated relay in any shipped relay default.
#[cfg(not(target_arch = "wasm32"))]
pub mod relay_defaults_lint;
// Phase B2b — only touched columns are pushed; joiners generate the rest.
pub mod touched_columns;
// The joiner harness the chunk-push suites share.
pub mod push_joiner;
pub mod render_depth;
mod torch_render; // Small cubes show the right part of their texture: torch, button, plate, lever handle, framed block.
pub mod building_variants; // Building variants — every wood's and stone's slab, stairs, door, trapdoor, gate and wall.
pub mod machine_index;
// Terrain T1 — the 256-block world and the per-world terrain generator.
pub mod tall_world;
pub mod twin_run; // Keep slice 1 — twin-run determinism (two seeded servers, one digest).
pub mod tick_determinism_lint; // Keep slice 1 — no wall clock or OS randomness in tick paths.
mod pace_lint; // Tier 3 S1 — a world's pace is written only on the paths T §2.2 names; unknown paces are refused.
mod chunk_record_lint; // Tier 3 S3 C4 — a chunk file is read and written through the record codec only (T §11.2).
mod chunk_records; // Tier 3 S3 C4 — free provenance in every chunk file: the writers, readers, binders, interrupted saves.
pub(crate) mod places; // Tier 3 S1 — the Hearth on the authority: founding, restoring, the break rule, the protection table.
pub(crate) mod places_system; // Tier 3 S1 — the Places system on the authority and in the lend window: scans, Life, recounts, villages, expiry, Creative.
mod irrigation; // W §3.7 — a live Aqueduct helps its neighbours through a crop loss and a restart.
mod places_deeds; // Tier 3 S2 B4a — the deeds Built and Tended: the seen set, kept credit, the day mark and admission.
mod free_provenance; // Tier 3 S3 C3 — free placement, free break, lifetime of the free bit on the local paths.
mod plan_paid_cells; // Tier 3 S3 C3b — a Plan build pays per cell: the list, the stamp, the cancel and the slip.
mod plan_review_c3c; // Tier 3 S3 C3c — the review of C3b: a replay settles by the standing bit, the ghost's price, the plaque, the anchor, the cancel, the verify order.
mod plan_review_c3q; // Tier 3 S3 C3q — the live-play findings of the review of C3c: a commission claims its site, refunds, the paid plaque, the ghost's price, the guide, a settlement writes nothing.
mod crews; // Tier 3 S7 — Crews for local seats: the grant, the pace, the scrubs, the restore filter and its bounds, every writer.
mod plan_cut_matrix; // Tier 3 S3 C3r — the restore presettles a Plan's standing cells: the cut-save matrix on real files, a foreign Plot, every restore site.
mod plan_review_c2h; // Tier 3 S3 C2h — the review of C2g: stores a stamp and the plaque never destroy, attachments back once, exact container settle, plaque height, locked order, a resumed build pays once.
mod works_mill; // Tier 3 S3 C2 — the Works machine: records, cycle, output, felling, grove, counting, a Plan's stamp.
mod bloomery; // Tier 3 S5 E1 — the Bloomery in the registry, its recipe from Survival, and footer 76.
mod bloomery_step; // Tier 3 S5 E2 — the Bloomery's machine step: fuel from the chest above, the feed, room, burn ticks.
pub(crate) mod bloomery_village; // Tier 3 S5 E3 — working Bloomeries count towards Iron; a played Hamlet becomes a Village; free iron.
mod gas_works; // Tier 3 S8a — the Gas Works: its step on the chest-above fuel, rest while full, the Air count, ask 12 and the Town.
mod gas_works_save; // Tier 3 S8a — the Gas Works through the save: footer 84, every writer, restore clamps, reopen and checkpoint.
mod place_asks; // Tier 3 S5 E3 — the closed asks on the authority (decision 8).
mod site_board_rows; // Tier 3 S5 E3 — a Site Board's ask rows: the board's Place, joined and local.
mod places_welcome; // Tier 3 S2 B5a — the Welcome: the one guest rule, the one decision, local seats and a lending host.
mod standing_show; // Tier 3 S2 B5b — how standing shows on the authority's table: the sign across a real day mark, the greeting, the Hearth found.
mod places_gave; // Tier 3 S2 B4b — the deeds Gave and Feasted and the standing_deeds policy.
mod places_blasts_save; // Tier 3 S2 B2 — the keg lighters through saves, restarts and a checkpoint.
mod places_guest; // Tier 3 S2 B3 — the guest rule for breaking and harvesting, pistons, falls and Plan stamps.
mod places_blasts; // Tier 3 S2 B2 — what a place spares from blasts and fire, on the authority.
mod places_interrupted; // Tier 3 S1 — a save cut after the chunk files and before world.dat, at all three sites.
mod places_restore; // Tier 3 S1 — restore must not change the future: save and load, checkpoint and restore.
mod places_reads; // Tier 3 S1 — what the Places reads see: evicted columns, every heat source.
pub(crate) mod places_joined; // Tier 3 S1 — the Hearth for a joiner: a real HostedServer and RemoteClient.
mod hearth_view_joined; // Tier 3 S1 — packet 82 HearthView: private to the opener, closes out of reach, stale messages ignored, the one body builder.
mod hearth_input; // Tier 3 S1 — the Hearth opens through Action::Use, rebound to a key and to a side button.
mod hand_strike_input; // Tier 3 S2 B1 — the hand strike follows Action::Use rebound to a key and to a side button, and never while focus or a modal holds the input.
mod places_state_joined; // Tier 3 S1 — packet 80 PlaceState: the snapshot, changes, gone, the client's map rule, the keyless rule, the lend window.
mod places_save; // Tier 3 S1 — WorldSave field 64: old saves, a torn meta, export, handover, Shelf baselines, lifetime.
pub(crate) mod tick_bench; // Keep slice 1 — #[ignore] release bench of GameServer::tick (handoff §8).
#[cfg(not(target_arch = "wasm32"))]
mod hosted_soak; // Opt-in full hosted tick and recovery exercise. See docs/testing/hosted-soak.md.
pub mod clock_save; // Keep slice 2a: the authority clock and joiner position across a restart.
pub(crate) mod authority_checkpoint; // Keep slice 2b: checkpoint and restore of the authority.
mod authority_checkpoint_refusals; // Keep slice 2b: what they refuse, under which code.
mod authority_checkpoint_resealed; // Keep slice 2b: bytes someone resealed, refused before they can hurt.
mod authority_checkpoint_records; // Keep slice 2b: what a restore does with the stored records.
mod authority_checkpoint_order; // Keep slice 3: restore order, digests over stored bytes, torn meta.
mod authority_checkpoint_limits; // Keep slice 3: every restore limit enforced at checkpoint.
mod authority_checkpoint_deaths; // Keep slice 3: a pending death is in the checkpoint.
mod authority_checkpoint_mutation; // Keep slice 3: every field of the save is bound, driven from the type.
mod authority_checkpoint_size; // Keep slice 3: the checkpoint's size doesn't follow the world's.
mod authority_checkpoint_pieces; // Keep slice 3: world.dat in fixed pieces, and reads that fail.
mod authority_checkpoint_builder; // Keep slice 3, ruling 1: the record set built from memory, equal to the disk.
mod authority_checkpoint_lava; // Keep slice 3, ruling 1: lava records that don't shift as the queue drains.
mod authority_checkpoint_carrier; // Carrier narrow fix (note 21): a joined seat mid-exchange is refused, never captured stale.
mod authority_checkpoint_rope; // Tier 3 S8g-2 step 5: the rope and the queued grapple edges in the checkpoint and digest.
mod grapple_authority; // Tier 3 S8g-2 step 2: the server's authority over a joiner's rope.
mod grapple_joined; // Tier 3 S8g-2 step 3: a joined seat's rope, client and server together.
mod grapple_peers; // Tier 3 S8g-2 step 4: other players' ropes and the host's seats' ropes.
pub(crate) mod works_build; // Tier 3 S9-4: stage builds, the settled-cell cost, the Build step scan and the Laid tally.
pub(crate) mod works_keystones; // Tier 3 S9-5: Keystones and sockets: the judge and the commit, hands, the lifecycle, the movers.
pub(crate) mod works_garden; // Tier 3 S9-6: the garden (Grown step): growth events, the planter, the funnel, the recheck, completion.
mod garden_lint; // Tier 3 S9-6: every growth write site calls the garden's hook.
mod socket_lint; // Tier 3 S9-5: only a judged commit counts a socket; every mover asks socket_refuses.
mod works_blocks; // Tier 3 S9-1: the Great Works blocks keyed, never items, tossed by a dispenser.
mod outbound_write_lint; // Tier 3 S17 (B27): every outbound write is classed; nothing rests on a stranger's server.
mod works_lint; // Tier 3 S9-1: the Work definitions and stage Plans, linted like trials.
mod works_save; // Tier 3 S9-2: field 69, its cap and reservation, its writers, restore and boundaries.
mod works_plaque; // Tier 3 S9-8: the Work Plaque, thanks, Ribbons and garlands at local seats.
pub(crate) mod works_raise; // Tier 3 S9-7: the Raise (holds), the two sizes, raising day and the gift (halos).
mod works_sofa; // Tier 3: each local seat is a person of its own in a Great Work (Keystones, holds, thanks, saves, boundaries).
mod works_site; // Tier 3 S9-3: keys and the participant rule, the site, the pick, the stone window's holder, the works phase.
mod save_guard; // The save guard: every world.dat writer refuses a world too big for its opener, before touching anything (Spec 02 §8.4, the save guard).
mod save_guard_sidecar; // The save guard over a selected-player open: a refused snapshot leaves the frozen seed sidecar (Spec 02 §8.4).
