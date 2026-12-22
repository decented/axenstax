//! Axe'n'Stax — Prototype build.
//!
//! Step 19: Splash screen + world management menu.
//!
//! Controls:
//!   WASD        — Move
//!   Mouse       — Look around
//!   Left click  — Break block
//!   Right click — Place block
//!   1-9         — Select block type
//!   Scroll      — Cycle block selection
//!   Space       — Jump (double-tap = toggle creative flight)
//!   Shift       — Sneak (descend in flight)
//!   Ctrl        — Sprint
//!   Escape      — Release mouse / quit
//!   F3          — Toggle debug overlay (position display)
//!   F7          — Toggle spawn-proof overlay (#8: red = mobs spawn here at night)
//!   M           — Open/close the full-screen map (#6)
//!   P           — (Workshop) Pin the blown-up block onto every instance
//!   K           — (Workshop) open the Wardrobe (design gallery)

// Phase 4b (2026-07-06): the two style lints we accept rather than fight —
// long-standing wide signatures in game_loop/renderer wiring, and egui/wgpu
// generic soup. Everything else is fixed, and check.sh now runs -D warnings.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]
// Android only: clippy flags `missing_const_for_thread_local` on thread_locals
// that ALREADY use `const { .. }` (save.rs, texture_registry.rs) — the macro
// expands differently for that target and the lint misfires. Desktop clippy
// (check.sh's -D warnings gate) is unaffected and still checks the rule.
#![cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]

// Cross-platform modules
mod action_identity;
mod action_queue;
mod action_results;
mod action_journal;
mod body_residency;
mod window_prediction;
mod window_actions;
// C3d runs 7 and 9 — typed block edits: the shared rule and the client's half.
pub(crate) mod strict_edits;
pub(crate) mod strict_doors;
pub(crate) mod strict_requests;
// C3d run 9 — a hand placement's meta, one pure rule (hoisted for typed edits).
mod placement_meta;
mod action_capacity;
mod action_wire;
mod recovery_bundle;
mod rebase_assembly;
mod staged_window;
mod strict_admission;
mod audio;
mod thunder;
mod controls;
// Settings → Controls: the one table of what every key and mouse button does,
// and its Settings list (Spec 05 §1.9).
mod keybindings;
mod trial_keys; // Trial how-to prose follows the player's key bindings.
mod keybindings_ui;
mod biome;
mod bloom;
mod block;
mod camera;
mod canopy; // Seasonal colour of sky-lit, natural deciduous leaves.
mod chunk;
mod chunk_record;
mod meta;
mod block_shape;
mod bed; // Playtest 12-01 (P3) — the two-cell bed: head and foot halves.
mod two_cell; // Playtest 12-01 (P3) — one companion rule for doors and beds.
mod building_variants;
mod block_update;
mod power;
mod beam;
mod graphics_settings;
mod grapple;
mod rope_wire; // Tier 3 S8g-2 — the rope on the wire: bounds and the one intake.
mod quality_governor;
mod draw_order;
mod input;
mod item;
mod item_kind;
mod objective_progress;
mod arena_build; // Living world S4 — building a trial arena into a world, renderer-free.
mod place_trial_ui; // Living world S4 — the end card's four-petal flower.
mod place_trial; // Living world S4 — `Objective::Place`: bloom probes, the recovery flower.
mod inventory;
mod mesh;
mod micro_model;
mod carried_light; // Off-hand slice 4 — the glow of a light a player holds in either hand.
mod lantern; // Off-hand slice 4 — the hand lantern: held, placed and hung.
mod micro_model_assets;
mod micro_model_registry;
mod mipmap;
mod npub;
mod official_overrides;
mod override_registry;
mod workshop;
mod workshop_painter;
mod physics;
mod placement;
mod pick_block;
mod pick_block_play;
mod play_mode;
mod rail;
mod cart;
mod player_intent;
mod raycast;
mod renderer;
mod resource_pack;
mod texture_anim;
mod texture_gen;
mod turbine_art;
mod turbine_shape;
mod texture_packs_web;
mod texture_registry;
mod look_art;
mod world;
mod world_light;
mod water_look;
mod worldgen_v3;
mod campfire_ui;
mod power_ui;
mod leaf_decay;
mod lighting;
mod nostrich;
mod nostrich_ride;
mod nostrich_vow;
mod water;
mod lava;
mod fire;
mod weather;
// Wind (Wind/Copper/Electricity wave §2.1) — a derived, deterministic breeze
// (tick + weather + seed + altitude). Nothing saved, nothing synced.
mod wind;
mod dispenser;
mod particles;
mod rain;
mod sound_captions;
mod game_sounds;
mod postcard;
mod postcard_flow;
mod fluids;
mod entity;
mod mob;
mod mob_ai;
mod combat;
// W2 survival basics — fall damage, drowning, difficulty table, death cause.
mod survival;
mod death_drops;
mod game_window;
// Display setting: the pure launch / F11 / save-debounce rules (native desktop).
mod window_plan;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod test_game_harness;
// Test tooling, never in a player build: the `scripted-rider` feature (off by default) builds the
// `axenstax-rider` binary on it (docs/testing/scripted-rider.md). Compiled for the unit tests too.
#[cfg(all(any(test, feature = "scripted-rider"), not(target_arch = "wasm32")))]
pub mod scripted_rider;
mod crafting;
mod crafting_catalogue;
mod scenario;
mod showcase;
mod showcase_ui;
mod open_stash;
mod craft_ui;
// C3a-1 — the inventory window's click rules, one pure model.
mod window;
mod window_ops;
mod window_events;
// C3b-1 — the container screens' click rules, shared by single-player, a
// joiner's mirror and the server; and a joined client's glue for them.
mod container_window;
mod container_client;
mod pack_wire;
mod pack_state;
mod pack_client;
mod recipe_book_ui;
mod egui_integration;
mod menu;
// Online play by contact — the lobby's people surface (your address, friends).
// Native only: there is no online play on the web taster.
#[cfg(not(target_arch = "wasm32"))]
mod friends_ui;
mod hud_ui;
mod hud_icons;
mod held_art;
mod inventory_art;
mod item_icon;
mod minimap;
mod map_ui;
mod waypoint;
mod worldedit;
mod world_exit;
mod spawn_overlay;
mod build_guide;
mod build_steps;
mod nbt;
mod schematic;
mod narration;
mod test_board;
mod my_servers;
mod server_resolve;
#[cfg(not(target_arch = "wasm32"))]
mod server_resolve_native;
mod admission;
// Online play by contact — WHO may join (identity), as distinct from `admission`
// above, which is WHETHER there is room (capacity). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod online_admission;
mod access_policy;
// The dedicated server's access policy on disk. Native only.
#[cfg(not(target_arch = "wasm32"))]
mod server_policy;
mod comms;
mod charter;
// Tier 3 S10a: the machine admin's signed household records, and capabilities, grants and limits
// resolved from them. Native only (the file-level cfg gates each).
mod admin;
mod capability;
mod contacts;
// Tier 3 S10a: each persona's own contacts, Keeps, servers and Signet files.
mod persona_store;
// Tier 3 S10a: the persona gate (approval, the local challenge, QR only) and approval in the book.
mod persona_gate;
// Tier 3 S10a: joins and doors without host proof, and the play limits at every arm.
mod join_rules;
// Tier 3 S10a (G3b-1): chat only tightens (the household's say, the receive filter, a shared screen).
mod chat_rules;
// Tier 3 S10a (G3b-2, decision 12): the look-alike warning, one rule for every surface.
mod look_alike;
// Tier 3 S10a (G4a): the grown-ups page in Settings (its model, and its egui half). Native only.
mod admin_page;
mod admin_ui;
mod guardian_copy;
// Online play by contact (2026-09-06) — the invite link/QR format. Native only:
// the web build is the anonymous local sandbox and carries no online surface.
#[cfg(not(target_arch = "wasm32"))]
mod invite;
// Keep invite links, return passes and My Keeps. Native only: the web build is the
// anonymous local taster (`tools/smoke/forbidden-symbol.mjs` checks).
#[cfg(not(target_arch = "wasm32"))]
mod keeps;
// A link tapped outside the game (Android: `axenstax://keep/...` in a message or a browser),
// held until the player is at the menu, and the JNI read of the Activity's intent.
#[cfg(not(target_arch = "wasm32"))]
mod launch_links;
#[cfg(target_os = "android")]
mod android_intent;
// The OS text prompt a touch text field or the touch Chat button asks for: async,
// one at a time (web `window.prompt()`, Android the activity's text dialog).
mod text_prompt;
// Android: AxenstaxActivity's text dialog and destroy flag, over JNI.
#[cfg(target_os = "android")]
mod android_jni;
// Android: the process ends once the game has ended (one winit event loop per
// process). Its decisions are pure and tested on every target.
#[cfg(any(target_os = "android", test))]
mod android_lifecycle;
// Online play by contact — the per-install runtime key + its persona
// attestation. Native only (bunker signing, profile/ files).
#[cfg(not(target_arch = "wasm32"))]
mod runtime_identity;
// Online play by contact — the encrypted setup handshake over public relays.
// Native only (tokio websockets, NIP-44, bunker-adjacent identity).
#[cfg(not(target_arch = "wasm32"))]
mod rendezvous;
// Online play by contact — NAT traversal (STUN, candidates, UPnP, punching).
#[cfg(not(target_arch = "wasm32"))]
mod nat;
// Online play by contact — host-side orchestration.
#[cfg(not(target_arch = "wasm32"))]
mod online_host;
// Online play by contact — joiner-side orchestration + the failure copy.
#[cfg(not(target_arch = "wasm32"))]
mod online_join;
// Online play by contact — the phone tap, the socket and the router, off-loop.
#[cfg(not(target_arch = "wasm32"))]
mod online_prep;
// Bounded handover protocol core. Native only; gameplay/UI integration is gated
// separately and these utilities neither publish nor start a host on their own.
#[cfg(not(target_arch = "wasm32"))]
pub mod handover;
// World handover — the GameState callers (host action, consent, pump, freeze).
#[cfg(not(target_arch = "wasm32"))]
mod handover_game;
#[cfg(not(target_arch = "wasm32"))]
mod personal_sync;
mod personal_inbox;
mod world_room;
#[cfg(not(target_arch = "wasm32"))]
mod kithmoot_keeper;
mod kick;
mod privacy;
#[cfg(not(target_arch = "wasm32"))]
mod server_card_publish;
#[cfg(not(target_arch = "wasm32"))]
mod console_settings;
#[cfg(not(target_arch = "wasm32"))]
mod console_telemetry;
#[cfg(not(target_arch = "wasm32"))]
mod console_snapshot;
#[cfg(not(target_arch = "wasm32"))]
mod operator_panel;
#[cfg(not(target_arch = "wasm32"))]
mod console_auth;
// Plain NIP-01 relay frames shared by the relay sockets (native only).
#[cfg(not(target_arch = "wasm32"))]
mod nostr_frames;
// One-off native start-up clean-up of retired mailbox files (BRIDGE).
#[cfg(not(target_arch = "wasm32"))]
mod retired_files;
// Signet contacts sync (native only) — docs/foundations/2026-10-01-signet-contacts-sync.md.
#[cfg(not(target_arch = "wasm32"))]
mod signet_contacts;
mod held_tool_model;
mod armour_model; // Armour as boxes: worn on the avatar, held in a hand, dropped on the ground.
mod item_model;
mod eating_play; // GameState half of eating you can see: start, age, crumbs, munch.
mod eating; // The bite you can see: the food comes up, loses bites, throws crumbs (Spec 05 §6.4.2).
mod brand;
mod splash_ui;
mod loading_screen;
mod exhibit;
mod image_bounds;
mod entity_model;
mod viewmodel;
mod game_loop;
mod chunk_stream;
// Batch meshing for freshly streamed columns (Spec 03 §10.2).
mod stream_mesh;
// Fixed-rate tick catch-up policy: backlog clamp + per-frame tick-time budget.
mod tick_catchup;
mod play_timing;
mod prediction; // Spec 04 §5.3 — a joiner's prediction + reconciliation of its own body.
mod block_interact;
mod falling_blocks;
mod support; // pt1124 — torches and lanterns drop when their support goes.
mod feast_client; // Living world S3 — the client half: local arms, confetti, bloom feed.
mod feast; // Living world S3 — the Feast rule (spec §3).
mod tally; // Living world S5 — the Tally: session counters and the container stock (spec §5).
mod tally_ui; // Living world S5 — the grown-up panel (F3): the Tally and world bloom.
mod authorship; // Living world S2 — who built a block (spec Tier 2 §2).
mod path_wear; // Living world Tier 2 S3 — grass walked over often becomes a Worn Path (spec §3).
mod shelf; // Living world Tier 2 S6 — the Commons Shelf, its fill byte and bloom's tended-shelf term (spec §6).
mod blight; // Living world Tier 2 S8 — monoculture blight on big single-crop fields (spec §8).
mod region_people; // Living world Tier 2 S10 — joiners are told b and u per region (spec §10).
mod places; // Living world Tier 3 S1 — Places: the pure core (Tier 3 spec §3, §4, §5.1, §6, §11).
mod places_edit; // Living world Tier 3 S1 — judging and applying a Hearth edit on a World (Tier 3 spec §3.1, §7.5).
mod places_fuse; // Living world Tier 3 S2 — the lighter rows of a burning keg on a World (Tier 3 spec §7.5).
mod places_save; // Living world Tier 3 S1 — WorldSave field 64: capture, restore, the export and handover identity rules (Tier 3 spec §11.2).
mod places_phase; // Living world Tier 3 S1 — the Places system's run, once every 20 ticks on every path (Tier 3 spec §11.1).
mod places_reads; // Living world Tier 3 S1 — what a Places step reads of a real World: scans, Life inputs, counts (Tier 3 spec §3.4, §5.1, §5.6).
mod places_client; // Living world Tier 3 S1 — the joined client's map of Places (Tier 3 spec §11.3).
mod hearth_wire; // Living world Tier 3 S1 — packet 82 HearthView: the private Hearth window's request, reply and per-connection state (Tier 3 spec §11.3).
mod works_wire; // Tier 3 S9-9 — Great Works on the wire: `PlaceView.works`, packet 85 WorkView (request, reply, per-seat state) and `ItemAction::Work`'s ops.
mod standing_show; // Living world Tier 3 S2 B5b — how standing shows: the villager greeting, the player's own sign, the lit Hearth (pure rules, Tier 3 spec §7.4).
mod standing_show_game; // Living world Tier 3 S2 B5b — the client's half of how standing shows: the passes, the lit Hearth, the line over a villager's head.
mod places_edge; // Living world Tier 3 S1 — what a seat sees at a Place's edge: the two-word toast and Satoshi's three lines (Tier 3 spec §11.4).
mod places_fed; // Living world Tier 3 S1 — freedom from hunger on the client: the one `fed` question a seat asks (Tier 3 spec §6.1).
mod hearth_game; // Living world Tier 3 S1 — the client's half of the Hearth window: opening, keeping true, closing (Tier 3 spec §11.3, §11.4).
mod hearth_return;
mod hearth_ui; // Living world Tier 3 S1 — the Hearth window (Tier 3 spec §11.4).
mod places_wire; // Living world Tier 3 S1 — packet 80 PlaceState: PlaceView, the authority's per-joiner plan (Tier 3 spec §11.3).
mod use_record; // Living world Tier 2 S3 — lived days and nights slept per region (spec §3).
mod gardener_lines; // Living world Tier 2 S9 — Satoshi's lines for a Worn Path and a Blighted Crop (spec §11).
mod succession; // Living world Tier 2 S5 — last seen and Plots passing on (spec §5).
mod site_board; // Living world Tier 2 S7 — Site Boards: a crew's job list (spec §7).
mod site_board_ui; // Living world Tier 2 S7 — the Site Board window.
mod site_board_client; // Living world Tier 2 S7 — the client half: where a window's op goes.
mod crew_mood; // Living world Tier 2 S7 — villagers' moods from a place's bloom (spec §7).
mod plan_builds; // Living world Tier 2 S4 — how often each Plan has been built here (spec §4).
mod plan_maker_game; // Tier 3 S11 H2 — the plaque and inspect windows' maker lines, "Show this is mine" and "Name your copy" for a local seat.
mod book_game; // Tier 3 books — the client side of writing: the book window, the sign editor gate, the guardian copy of a write.
mod plaque_game; // Tier 3 S6a — the plaque window's driver: the copy taken through it, its A and B presses (decision 10).
mod plan_copy; // Tier 3 S6a — where a plaque's kept Plan is looked up (decision 6).
#[cfg(not(target_arch = "wasm32"))]
mod plan_body_wire; // Tier 3 S6b-1 — packet 81 PlanBody: a joined seat's read of a plaque's Plan, exact chunks, bounded before allocation. Native only.
#[cfg(not(target_arch = "wasm32"))]
mod plan_upload_wire; // Tier 3 S6b-2 — packet 86 PlanUpload: a joined Mirror seat's Plan body in file form (build quote or capture credit), exact chunks under the host's acks. Native only.
mod window_pad; // The controller's focus in those windows: which button is framed, and what a press of A may do.
mod pad_menu; // The controller's menu in play (View): the Map, every item, Challenges, Satoshi and the commands.
mod window_pad_game; // Back and the controller in a seat's Great Work, Gate Arch and Hearth windows.
mod works_game; // Tier 3 S9-3 — the Foundation Stone window's game half: open, hold, pick, close.
mod works_plaque_game; // Tier 3 S9-8 — the Work Plaque window's game half: thanks, garlands, Ribbons, the light.
mod works_plaque_ui; // Tier 3 S9-8 — the Work Plaque window's egui.
mod works_shelf_game; // A Library shelf's window in play: a joined seat's and a local seat's.
mod works_shelf_ui; // A Library shelf's window (egui).
#[cfg(not(target_arch = "wasm32"))]
mod works_shelf_client; // A maker's own side of leaving a drawing: their Masters, the mark sent, the signature.
mod works_join_game; // Tier 3 S9-9 — the joined Great Works window: opened by a joined seat's Use, drawn from the server's body (packet 85).
mod works_ui; // Tier 3 S9-3 — the Foundation Stone window (egui).
pub mod works; // Tier 3 S9 — Great Works: the blocks' rules (keyed, never an item, joined refusals), the definitions and stage Plans (S9-1).
pub(crate) mod gates; // Tier 3 S12a — WorldSave field 68: each Gate Arch's line (destination persona, ordinal) and the one working arch (D4, D14, D15).
mod gate_checklist; // Rail polish — the arch window's checklist (by layout_of's rules) and the part-way ride note (client-side, no wire).
mod lighthouse_light; // The raised Lighthouse’s night signal on the lamp room glass.
mod gate_lamp; // Tier 3 S12a J3b-4 — the Signal Lamp drawn per viewer (D5, R-J3b2-3): Dark, Lit, LitForYou; no block light.
mod gates_wire; // Tier 3 S12a — packet 83 GateState: per-viewer lamp and has_line per arch, never a persona or key (D5).
mod gate_travel; // Tier 3 S12a J3b — riding a line out and home: the departure check (D1, D2, D9, D10) and the Transit (D8). Native only.
pub(crate) mod gate_travel_game; // Tier 3 S12a J3b — the GameState side: the gate trigger acted on at the frame boundary. Native only.
mod home_lines; // Tier 3 S12c — the way home kept on disk: far host persona -> home world folder (`home_lines.json`, per persona). Native only.
mod gate_travel_ui; // Tier 3 S12a J3b-2 — the Travelling screen and the arch window (egui). Native only.
mod gates_host; // Tier 3 S12a — the host book glue: the current Kin/Kith list and the one setter (D5, D13). Native only.
mod plan_tables; // Tier 3 S11 — WorldSave fields 66 and 67: who first drew each design here, and each mark's signed row (decisions 2, 3, 15; T2, T7, T9).
mod plan_keep_save; // Tier 3 S6a — WorldSave field 65: the keep's saved types, capture, restore and the migration of older plaques (decisions 2 and 6).
mod plan_keep; // Tier 3 S6a — the washed Plan behind every plaque, kept in world state (decisions 2 to 4).
mod plan_codec; // Tier 3 S11 — the version-aware encoding of a Plan and a plaque row, with their mark keys (T1, T2).
mod plan_meta; // A Plan cell's block state: what a capture keeps of the meta byte, how a turn rotates it, a door's or bed's second cell.
mod plan_claim; // Tier 3 S11 H2 — the maker lines, "Show this is mine" and naming your copy (decisions 2, 7, 10).
#[cfg(not(target_arch = "wasm32"))]
mod folio; // Tier 3 S11 H3b-1 — a persona's folio: every Plan it has held, on its own device (decision 8). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod drafting; // Tier 3 S11 H3b-1 — the Drafting Table's own action: "Draw from your folio" (decision 9). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod plan_file_action; // Tier 3 S11 H3b-2 — the Plan file actions, checked when they happen: the picker's request and its worker, the two limits (decision 10). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod plan_file_game; // Tier 3 S11 H3b-2 — the Drafting Table window and the Plan file pickers for a local seat. Native only.
#[cfg(not(target_arch = "wasm32"))]
mod drafting_ui; // Tier 3 S11 H3b-2 — the Drafting Table's window: its own two actions and a Builder's commission (decision 9). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod plans_from_outside; // Tier 3 S11 H4 — who may bring a Plan in from outside, and the gate before payment (decision 11). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod refused_marks; // Tier 3 S11 H4 — the marks a host refuses: `refused-marks.txt`, bounded, last good kept (decision 12). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod letters; // Tier 3 S13 — letters: a host's 30-day pass into one world for one non-contact (`<world dir>/letters.json`). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod plan_name; // Tier 3 S14 — names that travel: the maker's signed name on a Plan file (kind 27425). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod plan_file; // Tier 3 S11 H3a — the `.axeplan` file and the one admission path for a Plan from outside (decision 6; T3, T4, T5, T8). Native only.
mod plan_mark; // Tier 3 S11 — the maker's mark: keys, signing, two words and a persona's mark secrets (decisions 3, 5, 7).
mod plan_wash; // Tier 3 S6a — the washed copy of a Plan, and the shipped Plans' awarded forms (decision 1).
mod commons; // Living world S3 — Commons footprints and the Plot/Commons overlap rule (spec §4).
mod growth;
mod campfire;
mod campfire_food;
mod composter; // Spec 49 (Explosives) — the farming nitre-bed (Compost → Saltpetre).
mod explosion; // Spec 49 (Explosives) — Blasting Keg blast resolution (pure helpers + resolve_blast).
mod furnace;
mod furnace_ui;
mod wardrobe_store;
mod wardrobe_ui;
mod vendor;
mod vendor_ui;
mod chest;
mod chest_ui;
mod sign;
mod book;
mod book_ui;
mod writing;
mod sign_ui;
mod item_frame;
mod challenge_board_ui;
// #19 dynamic/animated asset authoring — Phase A skeleton data model + Phase B
// animation-set evaluator, now consumed by the Rig Studio (rig_studio_ui) +
// entity_model::build_rigged_vertices.
mod skeleton;
mod anim_set;
mod rig_studio_ui;
mod hostile_acts;
mod grave;
mod death;
mod hands;
mod mob_uses; // Off-hand review 3: the per-mob predicates (feed, tame, Lead, milk, shear, ride, trade, pet command) the chain's arms and the hand rule share.
mod tool_uses; // Off-hand review fixes: the per-target predicates the right-click arms and the hand rule share.
mod hand_strike; // Tier 3 S2 B1 — hand lighting: what a local seat's strike arms and the authority's `serve_strike` share.
mod shield; // Off-hand slice 5 — the shield: the front-arc block rule, wear and the raise.
mod shield_pose; // Off-hand slice 5 — where the shield's mesh goes in each view and pose.
mod spyglass; // pt1124 (0.2.43) — the Spyglass: the look (two triggers, one state), its ends and its raised pose.
mod hold_pose; // How a held item is carried: default, shield, or hanging by a handle (the hand lantern).
mod starter_kit;
mod inventory_sync;
mod joiner_save;
#[cfg(not(target_arch = "wasm32"))]
mod joiner_stage;
#[cfg(not(target_arch = "wasm32"))]
mod save_busy; // Whoever touches a world's folder waits for the thread saving into it.
#[cfg(not(target_arch = "wasm32"))]
mod save_transaction;
#[cfg(not(target_arch = "wasm32"))]
mod background_save; // The five-minute autosave, written on a thread of its own.
#[cfg(not(target_arch = "wasm32"))]
mod save_failure; // A save that returned an error: did world.dat commit all the same?
mod saved_item_slot;
mod personal_value;
pub(crate) mod progression;
pub(crate) mod gameplay_attachment;
#[cfg(not(target_arch = "wasm32"))]
mod gameplay_preparation;
pub(crate) mod quest_npcs;
mod plan_store;
mod bear_ai;
mod hyena_ai;
mod brigand;
mod brigand_hideout_gen;
mod salt_lick;
mod snowfall;
mod rubber;
mod bucket;
mod slingshot;
mod bounty;
mod bounty_ui;
mod tip_jar;
mod tip_jar_ui;
mod repair;
mod repair_ui;
mod plot;
mod market_hub;
mod market_hub_ui;
mod auction;
mod auction_ui;
mod bazaar;
mod blimp;
mod bazaar_ui;
mod inventory_explorer;
mod wolf;
mod horse_ai;
mod steed_save;
mod rabbit_ai;
mod goat_ai;
mod bee_ai;
mod squid_ai;
mod bee_hive;
mod species_ai;
mod pure_helpers;
mod armour;
mod tree_shapes;
mod crop_growth;
mod animal_products;
mod server_economy;
mod sapling;
mod tameable;
mod pet_bed;
mod workstation;
mod drying_rack;
mod papyrus;
mod plan;
mod plan_stop; // Auto jobs and the unused materials a starter can return to an open chest.
mod plan_mint; // C3c-3a — a joiner's Plans on the server's copy of its inventory, by marker.
mod plan_registry;
mod plan_ui;
mod plan_drawing;
mod latent_print;
mod blueprint_attach;
mod tether;
mod breeding;
mod genetics;
mod companion;
mod fishing;
mod fishing_view;
mod hopper;
mod piston;
mod builder;
mod commission_ui;
mod village_bell_ui;
mod villager;
mod village_gen;
mod satoshi;
mod station_plan; // Spec B §5.8 — the ready-made Railway Station Plan: a working Gate Arch layout and a country station round it.
mod profile_bundle;
mod trials;
mod trials_album_ui;
mod trials_diorama;
mod trials_diorama_ui;
mod trials_gallery;
mod trials_gallery_ui;
mod trials_island_build;
mod trials_island_flow;
mod trials_island_ui;
mod ui_safe_area;
mod home_ui;
mod worlds_ui;
mod world_detail_ui;
mod world_picture;
mod lobby_pages_ui;
mod play_together_ui;
mod stash_page_ui;
#[cfg(not(target_arch = "wasm32"))]
mod more_games;
#[cfg(not(target_arch = "wasm32"))]
mod more_games_ui;
mod trials_island_layout;
mod trials_unlock;
mod trials_loop; // Trials: Try again, Keep playing, Next and short titles.
mod ravine_gen;
mod mineshaft_gen;
mod villager_ui;
mod quest;
mod quest_play;
mod quest_wire;
mod quest_state;
mod quest_client;
mod quest_native;
mod reputation;
mod reputation_day;
mod economy;
mod raid;
mod millrace;
mod spawn_pref;
mod spawn_protection;
mod spawn_safety;
mod spawn_search;
mod spawning;
mod screen;
mod player_slot;
mod protocol;
mod signet;
mod skin_grid;
mod skin_hit;
mod skin_layers;
mod skin_paint;
mod skin_pose;
mod skin_uv;
mod skin_wardrobe;
mod skin_wardrobe_store;
mod commands;
mod cosmetics;
mod mc_import;
mod chat_ui;
mod reserve;
// Proof of Play — the per-strike HMAC-SHA256 hash + Satori vein algorithm
// (Spec 6 §2, §2.2c). Pure, deterministic, server-side.
mod proof_of_play;
mod break_drops;

// Gamepad + local-join coordination — cross-platform after spec 15.
// Native uses gilrs; WASM uses `navigator.getGamepads()`.
mod gamepad;
mod local_join;

// Native-only modules
mod save;
mod save_fence;
// CP15 (CP14 review HIGH-1): re-syncs of existing files and directories.
#[cfg(not(target_arch = "wasm32"))]
mod fsync;
// S11b G1 (hazard H1): the one exclusive file lock. Native only.
#[cfg(not(target_arch = "wasm32"))]
mod file_lock;
// S11b G1 (hazard H3): a bincode decode that keeps its limit.
mod bounded;
mod charged_decode;
// S11b G3b (hazard F1, helper H4): who a window, draft or request belongs to (persona + sign-in).
mod persona_bound;
mod save_format;
mod save_headroom;
mod world_open;
// One process at a time has a world open (Spec 02 §8.4). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod world_session;
mod data_dir;
// Transport, server sim, and HostedServer are cross-platform so single-player
// (alpha PWA target) can route through a local in-process HostedServer. The
// QUIC/LAN discovery layer below stays native-only because it depends on
// tokio + quinn, which don't run in wasm32-unknown-unknown.
mod transport;
mod server;
mod server_stream; // Phase B1 — the dedicated server's column streamer.
mod block_machines;
mod sim_machines;
mod server_machines;
mod machine_client;
mod crew_visuals; // Tier 3 S7 — a crew's beat on a local client: dust at the cell, hammer motes over villagers.
mod block_use; // C3b-2 — composters, drying racks, campfires, item frames and hives: one rule per block.
mod shot; // C3c-2 — a bow's or slingshot's shot: one rule for every seat, the server's for a joiner.
mod block_views; // C3b-2 — what joiners are shown of those blocks (`BlockEntityView`).
mod hosted_server;
// D3 — the single-player routing option (`--solo-hosted`) and the session kinds.
mod local_routing;
// Split-screen seats leaving a world in progress.
mod local_seats;
// FU3 — a client's block edits waiting past the server's per-tick budget.
mod edit_queue;
mod sim_clock;
mod sim_lend;
mod sim_mobs;
mod sim_death;
// Keep slice 1 — the authority's twin-run state digest (not the Fray `state_hash`). Tests only.
#[cfg(test)]
mod sim_digest;
// Keep slice 2b — the authority's canonical checkpoint and its restore. Native
// only: the web build is an offline taster with no authority to keep.
#[cfg(not(target_arch = "wasm32"))]
mod authority_checkpoint;
mod server_death;
// T1-5 — per-client bounded StateUpdate queue (split, budget, coalesce, resync).
mod state_outbox;
// B2a — server → joiner chunk push (sent-sets, pacing, chunk snapshots).
mod chunk_push;
// B2a — a joiner taking in pushed chunks (ordered apply, budgeted relight).
mod chunk_intake;
mod chunk_verdict;
#[cfg(not(target_arch = "wasm32"))]
mod network;
// Fray (peer-to-peer QUIC) as a ServerTransport / ClientTransport. Native only: it
// must never enter the wasm32 build.
#[cfg(not(target_arch = "wasm32"))]
mod fray_transport;
// "Host Game" and "Join Game" over Fray: the player's relays, a join in flight,
// the room code's status. Native only.
#[cfg(not(target_arch = "wasm32"))]
mod fray_play;
// The broadcaster serves online play's plain-QUIC host; nothing listens for it,
// since "Games on this network" hears Fray's beacon.
#[cfg(not(target_arch = "wasm32"))]
mod discovery;
// LAN play UX (gap-audit T2-10): host address + bind errors, and the
// "Games on this network" list. Native only — the web build has no multiplayer.
#[cfg(not(target_arch = "wasm32"))]
mod lan_host;
#[cfg(not(target_arch = "wasm32"))]
mod lan_ui;
// Tier 3 S10a (G4b-1): the hosting panel's page (Spec B §7.7). Native only.
mod hosting_panel;
mod remote_client;
// Tier 3 S6b-1 (B5) — a joined seat's read of a plaque's Plan (packet 81). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod plan_copy_client;
// Tier 3 S6b-2 (Agent 1b) — a joined seat's sender for packet 86 (uploads). Native only.
#[cfg(not(target_arch = "wasm32"))]
mod plan_upload_client;
// Tier 3 S6b-1 (B6) — a joined seat's take of the copy it read, its outcome and grant. Native only.
#[cfg(not(target_arch = "wasm32"))]
mod plan_take_client;
#[cfg(not(target_arch = "wasm32"))]
mod plan_build_panel; // Tier 3 S6b-2 (Agent 3) — the Plan Build panel's joined Auto (§11).
#[cfg(not(target_arch = "wasm32"))]
mod plan_build_client; // Tier 3 S6b-2 — a joined seat's build records: the lock predicted at send, settled at the outcome (§5.3, §R.1, §R.2).
#[cfg(not(target_arch = "wasm32"))]
mod plan_take_game;
mod remote_entities;
mod entity_broadcast;
mod remote_mobs;
// MP-D2c-1 — one riding rule, per tick, for every seat (single-player, host, server).
mod riding;
mod health_sync;
mod joiner_actions;
mod joiner_inventory;
// C3c-1 — block-edit uses: the shared rules, a joiner's use tag, the server's mirror.
mod use_edits;
// C2a — a joiner's eating and sleeping, decided by the server.
mod item_actions;
mod mob_interact;
mod local_mob_click;
// WebSocket transport — the native client's pipe to a dedicated server. Native only: the web
// build has no network join (Tier 3 S10a, decision 11), so it carries no WebSocket client.
#[cfg(not(target_arch = "wasm32"))]
mod ws_transport;
// Headless dedicated-server entry point (`--server`). Native-only — it never
// creates a window/renderer, so it runs on a GPU-less Docker host.
#[cfg(not(target_arch = "wasm32"))]
mod server_main;
// `--keep-world`: the world of a home Keep, run as its child process and spoken
// to over stdin/stdout only (`keep_pipe`). Native-only; opens no socket.
#[cfg(not(target_arch = "wasm32"))]
mod keep_pipe;
#[cfg(not(target_arch = "wasm32"))]
mod keep_world;
// Heartwood-backed server identity: delegated runtime key authorised by an
// operator's NIP-46 bunker. Native-only (uses `nostr`/`signet-nip46-client`).
#[cfg(not(target_arch = "wasm32"))]
mod server_identity;
// Native Signet sign-in driver (off-thread NIP-46 pairing for the lobby dialog).
#[cfg(not(target_arch = "wasm32"))]
mod native_signin;
// "Your relays" — the one relay list's editor (Spec 04 §1.9): settings panel,
// sign-in dialog and lobby. Native only; the web taster uses no relays.
#[cfg(not(target_arch = "wasm32"))]
mod relays_ui;
// Native OS file-dialog seam (world Export/Import + skin upload). Off-thread,
// mirrors native_signin's channel-report pattern. Never compiled on WASM.
#[cfg(not(target_arch = "wasm32"))]
mod native_file_dialog;
// Version + update-available indicator. Native-only: the web build is always
// current by construction, so the indicator would be meaningless there.
#[cfg(not(target_arch = "wasm32"))]
mod update_check;
// In-place AppImage self-updater — downloads + sha256-verifies + installs the
// newest Linux build over the running one when `update_check` reports an
// `Available` update with an AppImage reference. Native-only, same reason as
// `update_check`; further gated at the call site to a build that IS a
// running AppImage (see `self_update::running_appimage`).
#[cfg(not(target_arch = "wasm32"))]
mod self_update;
// Second update source for `update_check`: a kind-30063 Nostr release event,
// so an update can be discovered with no web server involved (the HTTP
// `latest.json` path is a single host and has gone dark before). Native-only,
// same reason as `update_check`/`self_update`.
#[cfg(not(target_arch = "wasm32"))]
mod nostr_release;
// Anti-X-ray chunk-stream obfuscation (Spec 8 §5.2.2) — buried ore → host rock
// in the data sent to clients. Pure + cross-platform (the server send-path and a
// future WASM spectator both need it); the foundation the networked spectator
// (design Phase 3) builds on. Currently unwired (no remote chunk send-path yet).
mod anti_xray;
// Cinematic Director (Phase 1) — a render-only camera rig detached from the
// avatar (six modes + keyframe paths). Native-only so the web bundle + the
// spectator/anti-X-ray surface are untouched. The replay Director (Phase 2)
// reuses these.
#[cfg(not(target_arch = "wasm32"))]
mod camera_path;
#[cfg(not(target_arch = "wasm32"))]
mod director;
// Cinematic replay (Phase 2) — the `.axereplay` format + recorder + native
// store, and the playback engine. Native-only. The Director (Phase 1) is the
// playback viewpoint.
#[cfg(not(target_arch = "wasm32"))]
mod replay;
#[cfg(not(target_arch = "wasm32"))]
mod replay_player;

// Test-only modules — integration harness (Spec 3 Layer B) plus the
// integration test suites that use it (Layer C). Both live inside the crate
// under `#[cfg(test)]` and run as LIBRARY tests (`cargo test --lib`) since the
// lib/bin split; they reach `pub(crate)` internals, which is why they stay here
// rather than under `tests/`.
// The money-word lint's single word list + shared scanner (see `copy_lint.rs`).
#[cfg(test)]
mod copy_lint;
// CPU-only world benchmark (`#[ignore]`; see the module doc).
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod perf_bench;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod test_harness;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod test_integration;
#[cfg(test)]
mod tick_laps;
// Misbehaving loopback relays for the relay-socket bounds (2026-12 security review).
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod test_relays;
// Tier 3 S10a (decision 11): the web build has no network join (reads the engine's own source).
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod web_rule_tests;
// A headless Keep-world join probe: one `#[ignore]`d, env-driven test that joins a
// Keep's AxeNStax world by room code through the real client path (see the module doc).
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod keep_join_probe;

// `touch_input` is cross-platform: the menu's text fields call `is_touch_device()`
// on every target (and ask `text_prompt` for the OS keyboard), so the
// module must always compile. The on-screen overlay drawing + touch-event handling
// run only where `touch_input::TOUCH_PLATFORM` is true (web + Android). A few
// helpers are reached only by tests (`note_mouse`,
// `BtnRect::overlaps`), so dead_code stays allowed on non-web, non-test builds —
// Android included.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
mod touch_input;

// WASM-only modules
#[cfg(target_arch = "wasm32")]
mod web_main;
#[cfg(target_arch = "wasm32")]
mod wasm_auth;
// Cross-platform archive helpers (pack/unpack + dedupe_world_name).
// No cfg gate — compiles on native and wasm32.
mod world_archive;
// Cross-platform: the world export scrub and the Plan author preflight that run
// before `world_archive::pack_world` on every share path (Spec "Between Worlds" §1).
mod world_export;
// Cross-platform: the one sanitiser for Plan, plaque and handle display text.
mod display_text;
// Native-only world export / import: bridges world_archive <-> on-disk folders.
// Uses std::fs, so wasm32 must not compile it.
#[cfg(not(target_arch = "wasm32"))]
mod native_world_io;
// Cross-platform: pure helpers are now in `world_archive`; wasm_save re-exports
// them and adds the IndexedDB/file-picker glue (wasm-only).
mod wasm_save;
#[cfg(any(target_arch = "wasm32", test))]
mod web_save;
#[cfg(target_arch = "wasm32")]
mod web_logger;

use std::sync::Arc;
use web_time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, KeyEvent, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use crate::block::BlockRegistry;
use crate::camera::CameraUniform;
use crate::input::InputState;
use crate::mesh::build_chunk_meshes;
use crate::renderer::Renderer;
use crate::world::World;
use crate::water::WaterSystem;
use crate::leaf_decay::LeafDecaySystem;

/// Tick rate: 20 TPS (Spec 05 Section 1.8)
const TICK_DURATION: Duration = Duration::from_millis(50);

/// Highest chunk-section Y — the one world constant (`world::MAX_CHUNK_Y`),
/// re-exported for the modules that reach it through `super::`.
use crate::world::MAX_CHUNK_Y;

/// Block reach distance (Spec 05 Section 2.5: 4.5 blocks survival)
const REACH_DISTANCE: f32 = 5.0;

/// Pets wave Task 13 — extra block/entity interaction reach granted while a
/// Reach Claw is the active hotbar item. See `GameState::effective_reach`.
pub const REACH_CLAW_BONUS: f32 = 2.0;

/// Max columns to generate + mesh per frame during streaming (after initial load)
const STREAM_BUDGET: usize = 4;

// `WORLD_NAME` and `HOTBAR_BLOCKS` (early-prototype defaults, predating the
// real world-management menu and item/inventory system) were removed here —
// zero references anywhere.

/// Escape (the Android Back key) while the Settings panel is open: close it and clear the flag,
/// returning to where it was opened from (the lobby menu, or the pause menu in a game). True
/// when it did, in which case Escape does nothing else; false leaves the usual Escape chain
/// (resume from the pause menu, quit from the bare lobby) to run.
pub(crate) fn escape_closes_settings(mode: &mut GameMode, panel: &mut crate::menu::SettingsPanelState) -> bool {
    match mode {
        GameMode::Menu(menu) if menu.show_settings => {
            menu.show_settings = false;
            // The page under Settings must not also step back on this press.
            menu.escape_spent = true;
            panel.open = false;
            panel.controls.cancel();
            true
        }
        GameMode::Paused { .. } if panel.open => {
            panel.open = false;
            panel.controls.cancel();
            true
        }
        _ => false,
    }
}

/// The physical key a key event is, for bindings and the Controls capture.
/// Android's Back button carries no physical code (winit reports it only as the
/// logical `BrowserBack`), so it is folded onto Escape here; any other
/// unidentified key is not ours to interpret.
fn physical_key_code(physical_key: PhysicalKey, logical_key: &Key) -> Option<KeyCode> {
    match physical_key {
        PhysicalKey::Code(code) => Some(code),
        _ if *logical_key == Key::Named(NamedKey::BrowserBack) => Some(KeyCode::Escape),
        _ => None,
    }
}

pub(crate) enum GameMode {
    Splash(crate::splash_ui::SplashState),
    /// Boxed — `MenuState` is by far the largest variant's payload (488 bytes),
    /// so boxing keeps the other variants (notably the frequently-matched
    /// `Playing`/`Paused`) from paying for its size.
    Menu(Box<crate::menu::MenuState>),
    /// Live, animated world-load state (native + WASM). Each frame drives
    /// `begin_load` (first frame) then `step_load` (a budget of columns) while
    /// painting `loading_screen::draw_loading_screen` with real progress + a
    /// rotating tip card — so the load never freezes the thread. Transitions to
    /// `Playing` once the queue is drained AND the minimum display time elapsed.
    Loading(crate::loading_screen::LoadingState),
    Playing,
    Paused { confirm_quit: bool, confirm_creative: bool },
}

/// Where the last painted texel landed, for Shift+click straight lines. The
/// fractional hit is kept alongside the resolved texel so the MIRRORED side of
/// a symmetric stroke can rule its own line: the stored hit is put back through
/// `skin_uv::mirror_hit` to get that side's start point, rather than the
/// mirrored half getting a lone dot while the primary half gets a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LastPaint {
    pub part: usize,
    pub face: usize,
    pub layer: crate::skin_uv::SkinLayer,
    pub frac_u: f32,
    pub frac_v: f32,
}

/// In-world avatar-paint session (replaces the retired Skin Studio panel state).
/// Lives only while a Workshop avatar mannequin is blown up + being painted.
pub(crate) struct SkinPaintSession {
    /// The Avatar WorkshopProject this session paints.
    pub project_id: u32,
    /// The wardrobe entry Pin writes back to (equipped by default; the chosen
    /// entry when arrived via "Your look → Edit").
    pub editing_id: crate::skin_wardrobe::SkinId,
    /// The working 64×64×4 RGBA buffer (seeded from `editing_id`'s skin).
    pub buffer: Vec<u8>,
    /// Are the clothes (overlay) shown AND selected for painting? One flag drives
    /// drawing, hit-testing and the panel caption together, so painting a pixel
    /// you cannot see is not expressible. Defaults from the skin itself — see
    /// [`crate::skin_layers::clothes_layer_has_content`].
    pub clothes_on: bool,
    /// Target pose: are the limbs separated so every face can be reached?
    pub limbs_apart: bool,
    /// Eased separation factor, 0 = together, 1 = apart. Lerps toward
    /// `limbs_apart`. Handed to BOTH the renderer and the hit-test.
    pub limbs_t: f32,
    /// Which tool the next click applies (Skindex parity, 2026-09-06). Replaces
    /// the old `erase: bool` — the eraser is a TOOL, and so are fill and the
    /// three shading brushes, so no two of them can be "on" at once. The
    /// eraser is still distinct from "no dye in hand", which cannot be
    /// expressed as a palette swatch but erases just the same.
    pub tool: crate::skin_paint::PaintTool,
    /// Texels already modified by a shading brush during the CURRENT stroke.
    /// Cleared on the mouse-down edge ([`SkinPaintSession::begin_stroke`]) and
    /// consulted by Lighten/Darken/Noise, so holding the button on one spot
    /// can't compound to white/black and a mirrored hit that folds onto the
    /// same texel can't apply twice.
    pub touched: crate::skin_paint::TouchedSet,
    /// Where the previous click landed, so Shift+click can rule a straight line
    /// from there to the new texel. `None` until the first paint of the session.
    pub last_paint: Option<LastPaint>,
    /// Recently-chosen colours, most-recent-first, capped at
    /// [`crate::skin_paint::RECENT_CAP`]. Fed by the wheel, the hex box, the dye
    /// swatches and the eyedropper alike.
    pub recent: Vec<[u8; 4]>,
    /// Edit buffer for the panel's `#rrggbb` box. Kept as raw text so a
    /// half-typed value ("#ff88") isn't fought over mid-keystroke — it only
    /// commits to `picked_color` when it parses.
    pub hex_input: String,
    /// Seeded RNG for the Noise brush. A plain LCG, not the `rand` crate: this
    /// has to build for wasm32 with no extra dependency.
    pub rng: crate::skin_paint::Lcg,
    /// Brush size for the whole brush family (Brush/Eraser/Lighten/Darken/
    /// Noise). Fill ignores it.
    pub brush: u32,
    /// Left/right symmetry (M toggles).
    pub mirror: bool,
    /// Eyedropper override: takes precedence over the held dye until cleared.
    pub picked_color: Option<[u8; 4]>,
    /// Which hotbar slot was held when `picked_color` was set (cleared on change).
    pub picked_slot: usize,
    /// Per-stroke undo snapshots (cap [`SkinPaintSession::HISTORY_CAP`]).
    pub undo: Vec<Vec<u8>>,
    /// Campaign S (2026-07-05) — redo snapshots (undone strokes). A new
    /// stroke clears this branch; same cap as `undo`.
    pub redo: Vec<Vec<u8>>,
    /// Which arm shape the mannequin (and therefore the hit-test, the grid and
    /// the footprint) is built on. Seeded from the entry being edited, changed
    /// live by the panel's Arms row, and written back to the entry on Pin —
    /// so what you paint on is what you end up wearing.
    pub arm_model: crate::skin_uv::ArmModel,
    /// Precision aids (2026-09-06) — the texel grid drawn over the mannequin
    /// and the memo that keeps it from being rebuilt every frame. On by
    /// default; L (or the panel row) toggles it. See [`crate::skin_grid`].
    pub grid: crate::skin_grid::GridAid,
}

impl SkinPaintSession {
    /// Cap on undo/redo history (per-stroke full-buffer snapshots). 64 × 16 KiB
    /// = 1 MiB per stack — cheap enough that a long painting session can be
    /// walked all the way back.
    pub const HISTORY_CAP: usize = 64;

    /// Which skin layer clicks land on. Clothes visible IS clothes selected.
    pub fn layer(&self) -> crate::skin_uv::SkinLayer {
        if self.clothes_on {
            crate::skin_uv::SkinLayer::Overlay
        } else {
            crate::skin_uv::SkinLayer::Base
        }
    }

    /// Ease the separation factor toward the target. Call once per frame with
    /// the frame delta; ~0.2 s to travel end to end so the limbs read as
    /// floating apart rather than teleporting.
    pub fn tick_limbs(&mut self, dt: f32) {
        const RATE: f32 = 5.0; // 1.0 / 0.2s
        let target = if self.limbs_apart { 1.0 } else { 0.0 };
        let step = RATE * dt;
        if (target - self.limbs_t).abs() <= step {
            self.limbs_t = target;
        } else if target > self.limbs_t {
            self.limbs_t += step;
        } else {
            self.limbs_t -= step;
        }
    }

    /// The player chose a colour (wheel, hex box, dye swatch, recent swatch or
    /// eyedropper). Records it as recent, refreshes the hex box, and puts the
    /// ERASER down — reaching for a colour means "paint with it". A shading
    /// brush is left selected: it ignores the colour, so swapping the tool out
    /// from under the player would be the surprise, not the courtesy.
    pub fn set_color(&mut self, c: [u8; 4]) {
        self.set_color_keep_hex(c);
        self.hex_input = crate::skin_paint::hex_of(c);
    }

    /// As [`SkinPaintSession::set_color`], but leaves the hex box's text alone.
    /// For the hex box itself: rewriting "#FF8800" to "#ff8800" under the
    /// player's cursor mid-keystroke is exactly the fight the edit buffer
    /// exists to avoid.
    pub fn set_color_keep_hex(&mut self, c: [u8; 4]) {
        self.picked_color = Some(c);
        if self.tool == crate::skin_paint::PaintTool::Eraser {
            self.tool = crate::skin_paint::PaintTool::Brush;
        }
        crate::skin_paint::push_recent(&mut self.recent, c);
    }

    /// B — walk the shading brushes (Brush → Lighten → Darken → Noise → Brush).
    /// Returns the newly-selected tool so the caller can announce it.
    pub fn cycle_tool(&mut self) -> crate::skin_paint::PaintTool {
        self.tool = self.tool.cycle_shading();
        self.tool
    }

    /// The mouse-down edge of a new stroke: reset the once-per-texel shading
    /// guard and snapshot for undo. `last_paint` deliberately SURVIVES — it is
    /// the anchor a Shift+click rules its line from, and that anchor is the
    /// previous stroke by definition.
    pub fn begin_stroke(&mut self) {
        self.touched.clear();
        self.snapshot_for_stroke();
    }

    /// A new stroke begins: snapshot the buffer for undo and drop any redo
    /// branch (painting after an undo forks history, like every editor).
    pub fn snapshot_for_stroke(&mut self) {
        self.undo.push(self.buffer.clone());
        if self.undo.len() > Self::HISTORY_CAP {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Step back one stroke. `true` if a snapshot was restored.
    pub fn undo_step(&mut self) -> bool {
        let Some(prev) = self.undo.pop().filter(|p| p.len() == self.buffer.len()) else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.buffer, prev));
        if self.redo.len() > Self::HISTORY_CAP {
            self.redo.remove(0);
        }
        true
    }

    /// Step forward again after an undo. `true` if a snapshot was restored.
    pub fn redo_step(&mut self) -> bool {
        let Some(next) = self.redo.pop().filter(|p| p.len() == self.buffer.len()) else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.buffer, next));
        if self.undo.len() > Self::HISTORY_CAP {
            self.undo.remove(0);
        }
        true
    }
}

#[cfg(test)]
mod skin_paint_session_tests {
    use super::SkinPaintSession;

    pub(crate) fn session(fill: u8) -> SkinPaintSession {
        SkinPaintSession {
            project_id: 0,
            editing_id: Default::default(),
            buffer: vec![fill; 16], // any consistent size — the methods only
            // compare lengths, so tests don't need a full 64×64×4 buffer
            clothes_on: false,
            limbs_apart: false,
            limbs_t: 0.0,
            tool: crate::skin_paint::PaintTool::Brush,
            touched: crate::skin_paint::TouchedSet::default(),
            last_paint: None,
            recent: Vec::new(),
            hex_input: String::new(),
            rng: crate::skin_paint::Lcg::new(1),
            brush: 1,
            mirror: false,
            picked_color: None,
            picked_slot: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            arm_model: crate::skin_uv::ArmModel::Classic,
            grid: Default::default(),
        }
    }

    #[test]
    fn clothes_on_selects_the_overlay_layer() {
        let mut s = session(0);
        assert_eq!(s.layer(), crate::skin_uv::SkinLayer::Base);
        s.clothes_on = true;
        assert_eq!(s.layer(), crate::skin_uv::SkinLayer::Overlay);
    }

    #[test]
    fn limb_separation_takes_a_fifth_of_a_second_at_different_rates() {
        for hz in [30_u32, 60, 120] {
            let mut s = session(0);
            s.limbs_apart = true;
            let mut timing = crate::play_timing::PlayTiming::default();
            let start = web_time::Instant::now();
            for frame in 0..=hz / 5 {
                let elapsed = web_time::Duration::from_secs_f64(frame as f64 / hz as f64);
                s.tick_limbs(timing.frame(start + elapsed).controls);
                if frame == hz / 10 {
                    assert!((s.limbs_t - 0.5).abs() < 1e-5, "halfway at {hz} Hz");
                }
            }
            assert!((s.limbs_t - 1.0).abs() < 1e-5, "fully apart at {hz} Hz");
        }
    }

    #[test]
    fn limbs_ease_to_the_target_and_stop() {
        let mut s = session(0);
        s.limbs_apart = true;
        for _ in 0..100 {
            s.tick_limbs(1.0 / 60.0);
        }
        assert_eq!(s.limbs_t, 1.0, "settles exactly on the target");
        s.limbs_apart = false;
        for _ in 0..100 {
            s.tick_limbs(1.0 / 60.0);
        }
        assert_eq!(s.limbs_t, 0.0);
    }

    #[test]
    fn undo_then_redo_round_trips_and_new_stroke_clears_redo() {
        let mut s = session(0);
        // Stroke 1: snapshot, then paint the buffer to 1s.
        s.snapshot_for_stroke();
        s.buffer = vec![1; 16];
        // Undo → back to 0s; redo → forward to 1s.
        assert!(s.undo_step());
        assert_eq!(s.buffer, vec![0; 16]);
        assert!(s.redo_step());
        assert_eq!(s.buffer, vec![1; 16]);
        // Undo again, then a NEW stroke forks history: redo branch is gone.
        assert!(s.undo_step());
        s.snapshot_for_stroke();
        s.buffer = vec![2; 16];
        assert!(s.redo.is_empty(), "a new stroke clears the redo branch");
        assert!(!s.redo_step(), "nothing to redo after the fork");
        // And undo still walks back through the fork.
        assert!(s.undo_step());
        assert_eq!(s.buffer, vec![0; 16]);
    }

    #[test]
    fn history_caps_hold() {
        let mut s = session(0);
        for i in 0..(SkinPaintSession::HISTORY_CAP as u8 + 16) {
            s.snapshot_for_stroke();
            s.buffer = vec![i; 16];
        }
        assert_eq!(s.undo.len(), SkinPaintSession::HISTORY_CAP);
        let mut undone = 0;
        while s.undo_step() {
            undone += 1;
        }
        assert_eq!(undone, SkinPaintSession::HISTORY_CAP);
        assert_eq!(s.redo.len(), SkinPaintSession::HISTORY_CAP);
    }

    // ── Skindex-parity tool set (2026-09-06) ──────────────────────────────

    #[test]
    fn choosing_a_colour_records_it_and_fills_the_hex_box() {
        let mut s = session(0);
        s.set_color([255, 136, 0, 255]);
        assert_eq!(s.picked_color, Some([255, 136, 0, 255]));
        assert_eq!(s.recent, vec![[255, 136, 0, 255]]);
        assert_eq!(s.hex_input, "#ff8800");
    }

    #[test]
    fn choosing_a_colour_puts_the_eraser_down() {
        // Reaching for a colour means "paint with it" — the same rule the
        // `erase` bool carried before the tool enum existed.
        let mut s = session(0);
        s.tool = crate::skin_paint::PaintTool::Eraser;
        s.set_color([1, 2, 3, 255]);
        assert_eq!(s.tool, crate::skin_paint::PaintTool::Brush);
    }

    #[test]
    fn choosing_a_colour_leaves_a_shading_brush_selected() {
        // Lighten/Darken/Noise don't use the colour, but picking one while
        // they're up must not silently swap the tool out from under the kid.
        let mut s = session(0);
        s.tool = crate::skin_paint::PaintTool::Darken;
        s.set_color([1, 2, 3, 255]);
        assert_eq!(s.tool, crate::skin_paint::PaintTool::Darken);
    }

    #[test]
    fn b_walks_the_shading_brushes_on_the_session() {
        let mut s = session(0);
        assert_eq!(s.cycle_tool(), crate::skin_paint::PaintTool::Lighten);
        assert_eq!(s.cycle_tool(), crate::skin_paint::PaintTool::Darken);
        assert_eq!(s.cycle_tool(), crate::skin_paint::PaintTool::Noise);
        assert_eq!(s.cycle_tool(), crate::skin_paint::PaintTool::Brush);
        assert_eq!(s.tool, crate::skin_paint::PaintTool::Brush);
    }

    #[test]
    fn a_new_stroke_clears_the_per_stroke_shading_guard() {
        // Each press starts a fresh once-per-texel budget, so a second click on
        // the same spot darkens it again — but holding the button does not.
        let mut s = session(0);
        s.touched.insert((3, 4));
        s.begin_stroke();
        assert!(s.touched.is_empty(), "the touched set resets per stroke");
        assert_eq!(s.undo.len(), 1, "and the stroke still snapshots for undo");
    }

    #[test]
    fn empty_stacks_are_noops() {
        let mut s = session(7);
        assert!(!s.undo_step());
        assert!(!s.redo_step());
        assert_eq!(s.buffer, vec![7; 16], "buffer untouched by no-op steps");
    }
}

/// The browser takes no part in a world handover: play is never held.
#[cfg(target_arch = "wasm32")]
impl GameState {
    pub(crate) fn handover_holds_play(&self) -> bool {
        false
    }
    pub(crate) fn handover_blocks_world_action(&mut self) -> bool {
        false
    }
}

/// Every platform: the end-card "Try again" actions, through the handover
/// gate (native: `handover_game`; the browser never holds play).
impl GameState {
    /// The trial-complete "Try again" (gated, review LOW-5).
    pub(crate) fn trial_try_again(&mut self, trial_id: &str) {
        if self.handover_blocks_world_action() {
            return;
        }
        self.trial_outcome = None;
        self.start_trial(trial_id);
        self.capture_cursor();
    }

    /// The one "Try again" for a Challenge (end card and pause menu, via
    /// `pause_try_again`). A run that needs a world of its own (an arena, a kit
    /// or a cleared bag: `world_exit::needs_fresh_world`) or that runs in its
    /// fresh arena gets a fresh arena, relaunched through the same path as the
    /// gallery's Play: the world remade, the arena and its mobs laid, the kit
    /// handed out once. In a multiplayer session that hop would drop the player
    /// or their guests, and a run restarted in place would keep what the first
    /// run used up (dead raiders, a founded Place), so it is refused in plain
    /// words. Only an overlay that needs nothing of its own (`/scenario` in the
    /// player's own world) restarts in place. Gated (review LOW-5).
    pub(crate) fn scenario_try_again(&mut self) {
        if self.handover_blocks_world_action() {
            return;
        }
        let Some(def) = self.scenario.as_ref().map(|s| s.def().clone()) else { return };
        match crate::world_exit::retry_mode(&def, self.scenario_fresh_arena, self.networked()) {
            crate::world_exit::RetryMode::FreshArena => {
                self.relaunch_in_fresh_arena(def, None);
            }
            crate::world_exit::RetryMode::InPlace => {
                self.start_scenario(def);
                self.capture_cursor();
            }
            crate::world_exit::RetryMode::Refused => {
                self.toast = Some((
                    crate::world_exit::ARENA_ONLINE_REFUSAL.to_string(),
                    web_time::Instant::now() + std::time::Duration::from_secs(5),
                ));
            }
        }
    }
}

pub(crate) struct GameState {
    /// Name of the currently loaded world.
    pub(crate) world_name: String,
    pub(crate) renderer: Renderer,
    pub(crate) window: crate::game_window::GameWindow,
    pub(crate) world: World,
    pub(crate) registry: BlockRegistry,
    pub(crate) biome_gen: crate::biome::BiomeGenerator,
    pub(crate) input: InputState,
    pub(crate) audio: crate::audio::AudioEngine,
    pub(crate) last_tick: Instant,
    pub(crate) tick_accumulator: Duration,
    /// Wall-clock time the last frame was paced (Spec 39 A3 frame cap). Native
    /// sleeps off the remainder; WASM (paced by requestAnimationFrame) skips a
    /// render that comes sooner than the cap interval.
    pub(crate) frame_pace_instant: Instant,
    /// Web frame-cap deadline (Perf B1); `frame_pace_instant` is its epoch.
    #[cfg(target_arch = "wasm32")]
    pub(crate) frame_cap: crate::graphics_settings::FrameCap,
    /// The display's period as seen by rAF ticks (web; feeds the governor's target).
    #[cfg(target_arch = "wasm32")]
    pub(crate) raf_period: crate::quality_governor::RafPeriod,
    pub(crate) show_debug: bool,
    /// #6 — minimap render state (explored-map cache + last baked texture +
    /// refresh throttle). Empty/None until the first frame paints it.
    pub(crate) minimap: crate::minimap::MinimapView,
    /// #6 — full-screen map overlay (M outside the Workshop). Shares the
    /// minimap's explored-tile cache; has its own centre/zoom/texture.
    pub(crate) map_screen: crate::minimap::MapScreen,
    /// #8 — spawn-proof overlay toggle (F7). When on, red wireframe markers
    /// paint surface cells where a mob can spawn at night.
    pub(crate) spawn_overlay: bool,
    /// Campaign S — the skin-paint colour picker window (C toggles it while an
    /// avatar paint session is open). Counts as a UI modal so the cursor frees.
    pub(crate) skin_picker_open: bool,
    /// Paint-panel buttons resolved on the next tick. The panel borrows the
    /// session mutably to draw, so the actions it triggers cannot run inline.
    pub(crate) pending_skin_undo: bool,
    pub(crate) pending_skin_redo: bool,
    pub(crate) pending_skin_pin: bool,
    /// #9 — active blueprint build-guide (a plan projected at an origin),
    /// rendered as status-coloured ghosts. `None` = no guide active.
    pub(crate) build_guide: Option<crate::build_guide::BuildGuide>,
    /// #24 — accessibility narration throttle (speaks the hotbar selection on
    /// change when `graphics.narration_enabled`).
    pub(crate) narrator: crate::narration::Narrator,
    /// Loaded column tracking for chunk streaming
    pub(crate) loaded_columns: ahash::AHashSet<(i32, i32)>,
    /// Test Lab: index into the ranked `test_board` registry of the mission
    /// Satoshi is currently offering. Session-only (not persisted), so resuming
    /// just restarts the list.
    pub(crate) mission_idx: usize,
    /// Test Lab: the ranked mission list, loaded once per world (lazily) from the
    /// embedded `test_board` registry. Empty outside a Test Lab world.
    pub(crate) mission_registry: Vec<crate::test_board::TestItem>,
    /// Trials (⚡ Race): the live attempt, `Some` while a trial is running.
    pub(crate) active_trial: Option<crate::trials::ActiveTrial>,
    /// Trials: a finished trial's result — `Some` shows the "Well done!" panel
    /// (Back to Trials / Try again), cleared when the player picks one.
    pub(crate) trial_outcome: Option<crate::trials::TrialOutcome>,
    /// Trials: personal bests per trial id (+ the ghost of each best run).
    /// Cross-world within a session; persisted to the local trials store.
    pub(crate) trial_bests: crate::trials::TrialBests,
    /// Trials: this run's postcard (the moment, the capture, the picture shown
    /// on the completion card). Reset by a new run, a retry or a new world.
    pub(crate) postcard: crate::postcard_flow::PostcardFlow,
    /// Columns still to generate+mesh during a `GameMode::Loading` world entry.
    /// Built by `chunk_stream::begin_load`, drained by `step_load` over frames
    /// so the load screen animates instead of freezing. Empty outside loading.
    pub(crate) load_queue: std::collections::VecDeque<(i32, i32)>,
    /// Chunk meshes queued for rebuild, drained at a per-frame budget (Spec 39
    /// A4) so a lighting/boundary edit storm can't stall a frame. The edited
    /// block's own chunk still rebuilds immediately for instant feedback.
    pub(crate) dirty_mesh_chunks: ahash::AHashSet<(i32, i32, i32)>,
    /// Counter for falling block ticks (runs every 4 ticks at 20 TPS = 5 Hz)
    pub(crate) falling_tick_counter: u32,
    /// Water flow system
    pub(crate) water: WaterSystem,
    /// Campaign B — lava flow (mirrors `water`; shorter range, slower, freezes
    /// to obsidian on water contact).
    pub(crate) lava: crate::lava::LavaSystem,
    /// Fire spread (2026-07-04 gap-fill wave) — scheduled burn/spread events;
    /// rain douses, `fire_spread_enabled` gates fuel consumption.
    pub(crate) fire: crate::fire::FireSystem,
    /// Particle framework (2026-07-05) — client-side visual pool (never
    /// touches save/protocol/server). Simulated per-FRAME with real dt.
    pub(crate) particles: crate::particles::ParticleSystem,
    /// Local shelter cues and the shared speaker mix, independent of particle quality.
    pub(crate) rain: crate::rain::Rain,
    pub(crate) wheel_sound: crate::audio::wheel::WheelSound,
    pub(crate) creature_sounds: crate::game_sounds::CreatureSounds,
    pub(crate) sound_captions: crate::sound_captions::Captions,
    pub(crate) event_sounds: crate::game_sounds::events::EventSounds,
    /// Scratch instance vec reused every frame (no steady-state allocs).
    pub(crate) particle_instances: Vec<crate::mesh::ParticleInstance>,
    /// Frame clock for the particle sim's dt.
    pub(crate) last_particle_frame: Instant,
    /// Ambient-emitter pulse accumulator (rain/snow/fire ambience fire every
    /// ~0.15 s, not every frame).
    pub(crate) particle_ambient_accum: f32,
    /// Thunderstorm tier (2026-07-05): while `tick_counter < this`, the rain
    /// is a storm — lightning strikes roll. Transient like the rain window.
    pub(crate) weather_storm_until: u64,
    /// Lightning flash intensity 0..1, decays per frame; briefly boosts sky
    /// brightness + sky colour so the whole world blinks white.
    pub(crate) lightning_flash: f32,
    /// Thunder rumbles held back until the flash has been seen (`thunder.rs`).
    /// Presentation only; a countdown stepped once per logic tick.
    pub(crate) thunder_queue: crate::thunder::ThunderQueue,
    /// Previous-frame in-water flags for ECS entities (mob/item splash edge
    /// detect). Client-visual bookkeeping only; rebuilt every frame.
    pub(crate) entity_was_in_water: ahash::AHashMap<hecs::Entity, bool>,
    /// Leaf decay system
    pub(crate) leaf_decay: LeafDecaySystem,
    /// ECS world for mobs and other entities
    pub(crate) ecs: hecs::World,
    /// World time in ticks (0-23999, wraps). 0=sunrise, 6000=noon, 12000=sunset, 18000=midnight.
    pub(crate) world_time: u32,
    /// World-time advance per tick. 1 = standard 20-min day; 4 = 5-min alpha day.
    /// Configurable at runtime via `/time speed <n>`.
    pub(crate) world_time_step: u32,
    /// The natural reputation day: its progress is saved with the world's
    /// clock (`sim_clock::SavedClock`), never as a player's or a phase clock.
    pub(crate) reputation_day: crate::reputation_day::DayClock,
    /// Keep slice 2a — the world's count of nights, kept here so a save has it.
    /// On a lent world this is the server's, read back with its clock.
    pub(crate) night_calendar: crate::item_actions::NightCalendar,
    /// Which calendar `night_calendar` counts in (`GameServer::calendar_id`).
    pub(crate) calendar_id: [u8; 16],
    pub(crate) reputation_day_offer: Option<crate::reputation_day::DayOffer>,
    /// Monotonic tick counter — never wraps. Used for UI timestamps where
    /// `world_time` (5-min wrap on alpha) would alias.
    pub(crate) tick_counter: u64,
    /// Proof-of-Play server secret (32 bytes). Derived from the world seed
    /// at world creation for alpha; production loads from env var per Spec
    /// 6 §1.3. Drives the per-strike HMAC + Orange-Bitcoin-Gem vein
    /// algorithm (Spec 6 §2 / §2.2c).
    pub(crate) pop_server_secret: [u8; 32],
    /// Proof-of-Play epoch id. Always 0 in alpha; rotates per Spec 6 §2.6
    /// when seasonal commitment scheme is wired.
    pub(crate) pop_epoch_id: u32,
    /// Chat overlay state (input field, log, history). Single-player only in v1.
    pub(crate) chat: chat_ui::ChatState,
    /// Spec 40 — the Workshop face-painter panel (the 16×16 paint-grid UI). Opened
    /// via `/ws edit <asset>` in the Workshop; single editor (player 0) in v1.
    pub(crate) workshop_painter: workshop_painter::WorkshopPainterUi,
    /// Spec 40 — the mannequin "play" toggle: when true, mob mannequins in the
    /// Workshop animate their walk cycle (preview); when false they stand still
    /// (the default — a posable mannequin). Toggled by `/ws play`.
    pub(crate) workshop_play: bool,
    /// Workshop Phase 5 Task 6 — Wardrobe panel open flag. `true` while the K-key
    /// panel is visible; cursor is released while open.
    pub(crate) wardrobe_open: bool,
    /// Wave 6 — challenge board open flag (feature-coverage Phase 6). `true`
    /// while the J-key board is visible; cursor released + gameplay gated.
    pub(crate) challenge_board_open: bool,
    /// The controls card (`controls.rs`) — shown once on first spawn per device
    /// (`graphics.controls_card_seen`) and reopened from the pause menu's
    /// "Controls" button. A modal for player 0 like `challenge_board_open`
    /// (frees the cursor, freezes movement, Esc / "Got it" closes it).
    pub(crate) controls_card_open: bool,
    /// #19 Rig Studio open flag (Y key). Cursor released + gameplay gated while open.
    pub(crate) rig_studio_open: bool,
    /// Trials — the in-game objective / help pop-up is showing (H key). A
    /// NON-blocking overlay (the game + any race clock keep running behind it),
    /// so you can glance at "what to do + progress" and dismiss with H.
    pub(crate) show_objective: bool,
    /// A solo player can alternate keyboard and pad. Remember which opened
    /// Steps so its help table and dismiss hint follow that choice.
    pub(crate) steps_with_pad: bool,
    /// Trials — Satoshi's spoken intro card for the trial that just started:
    /// `(title, intro, expiry)`. Shown as a non-blocking Satoshi speech card at
    /// the top of the screen for a few seconds on trial start (his `intro` from
    /// `scenario::trial_satoshi`). The opening Steps card keeps the line
    /// until dismissed. Standalone notices auto-clear at `expiry`.
    pub(crate) satoshi_brief: Option<(String, String, Instant)>,
    /// #19 Rig Studio authoring state (selected skeleton + per-part block assignments).
    pub(crate) rig_studio: rig_studio_ui::RigStudioState,
    /// Workshop Phase 5 Task 6 — the block selected in the Wardrobe's left column.
    /// `None` = nothing selected (right pane is empty).
    pub(crate) wardrobe_block: Option<crate::block::BlockId>,
    /// Workshop Phase 5 Task 6 — in-progress rename edit buffer: `(block, design_id, name)`.
    /// `Some` while the rename text field is active for a specific design; committed or
    /// cancelled by the panel.
    pub(crate) wardrobe_rename: Option<(crate::block::BlockId, u32, String)>,
    /// Spec 40 persistence — the player wardrobe changed this session and needs a
    /// debounced save (mirrors the world autosave dirty cadence).
    pub(crate) wardrobe_dirty: bool,
    /// Debounce counter for the wardrobe save (ticks since last flush).
    pub(crate) wardrobe_save_counter: u32,
    /// Async load slot for the player-global wardrobe blob (WASM Stash). Outer
    /// Option = "a load completed"; inner Option = the bytes (None = nothing stored).
    /// Drained at frame top (wasm32-only drain in game_loop.rs, invisible to a
    /// native `cargo clippy` run).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) wardrobe_load_slot: std::rc::Rc<std::cell::RefCell<Option<Option<Vec<u8>>>>>,
    /// The player edited the wardrobe this session — a late async load must NOT
    /// clobber it (mirrors `skin_user_acted`).
    pub(crate) wardrobe_user_acted: bool,
    /// "Remember my designs on entry" preference (default true). When false a world
    /// is entered at standard (stock + official); the saved wardrobe is untouched.
    pub(crate) wardrobe_remember: bool,
    /// Cinematic Director (Phase 1) — a render-only camera rig detached from the
    /// avatar, on the primary viewport (slot 0). Transient; never serialized.
    /// Native-only (the web bundle is untouched).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) director: crate::director::DirectorCamera,
    /// Cinematic replay (Phase 2c) — `Some` while a single-player session is being
    /// recorded to a `.axereplay`. One frame is teed per sim tick from
    /// `network_send_input`. Transient; never serialized. Native-only.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) replay_recorder: Option<crate::replay::ReplayRecorder>,
    /// Cinematic replay (Phase 2c) — `Some` while a recorded `.axereplay` is being
    /// played back by the Director (render-only re-application of recorded state).
    /// Transient. Native-only.
    // BRIDGE: never read yet — no UI drives replay playback (see replay.rs's
    // list_replays/load_replay, also unwired). Set to None and never touched.
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(dead_code)]
    pub(crate) replay_player: Option<crate::replay_player::ReplayPlayer>,
    /// Registered slash commands (built-ins + future game-specific).
    pub(crate) cmd_registry: commands::CommandRegistry,
    /// Current game mode (menu or playing)
    pub(crate) mode: GameMode,
    /// Ticks since last autosave (autosave every 5 minutes = 6000 ticks at 20 TPS)
    pub(crate) autosave_counter: u32,
    /// P8 — weather. The `tick_counter` value at which the current rain ends;
    /// it's raining while `tick_counter < weather_rain_until`. Saved with the
    /// world's clock (`sim_clock::SavedClock`); a save from before that starts clear.
    pub(crate) weather_rain_until: u64,
    /// `/weather clear` — the `tick_counter` until which no new rain is rolled
    /// (`Weather::clear_until`). Saved with the clock (`WorldSave.weather_clear_until`,
    /// read and written through `GameState::weather` / `set_weather`); a joiner's
    /// copy is always 0 (it rolls no weather).
    pub(crate) weather_clear_until: u64,
    /// Wind, Copper & Electricity wave §4 — the `weather_lock` applied on the
    /// PREVIOUS tick, so the loop can tell a lock being held from one being
    /// released. A pinned window is re-stamped a full in-game minute ahead every
    /// tick; without this the residue would sit there for up to 60 s after the
    /// trial ended (`weather::apply_lock`). Saved with the window.
    pub(crate) weather_lock_applied: Option<String>,
    /// Wind, Copper & Electricity wave §2.3 — the sea-level wind sample for the
    /// current tick, taken once in the power step and read back by the render
    /// path (the Windmill hover label + the F3 read-out) so all three agree.
    /// Derived, never saved, never synced: `wind::sample(tick, weather, seed)`.
    pub(crate) wind: crate::wind::WindSample,
    /// Per-device graphics / quality settings (Spec 39). Single source of truth
    /// for render distance, render scale, FOV, sensitivity, frame limit, fog.
    /// Loaded from persistent storage at startup; default = High (today's look).
    pub(crate) graphics: crate::graphics_settings::GraphicsSettings,
    /// Source of truth for how the player interacts with the world (Spec 05 §8).
    /// `is_creative` below is a single-writer cached projection of this — see
    /// `set_play_mode`. Never write `is_creative` directly; always go through
    /// `set_play_mode` so the cache can't drift.
    pub play_mode: crate::play_mode::PlayMode,
    /// True when current world is in creative mode
    pub(crate) is_creative: bool,
    /// Per-world flag — when false, the T / `/` chat overlay is gated
    /// off and slash-commands are unavailable. Set from `WorldMeta.commands_enabled`
    /// on world load. Defaults to true (matches behaviour before the flag
    /// existed).
    pub(crate) is_commands_enabled: bool,
    /// Spec 49 (Explosives) — runtime cache of `WorldMeta.explosives_enabled`.
    /// When false, Blasting Keg detonations no-op (hand-lit AND electrical) and
    /// break no blocks. Set from meta on world load; defaults to true.
    pub(crate) explosives_enabled: bool,
    /// Runtime cache of `WorldMeta.fire_spread_enabled` (2026-07-04). When
    /// false, fire never consumes flammable blocks (still ignites + burns out).
    pub(crate) fire_spread_enabled: bool,
    /// Difficulty level from world metadata ("peaceful", "easy", "normal", "hard")
    pub(crate) difficulty: String,
    /// Gamepad input system — native uses gilrs, WASM uses the browser's
    /// `navigator.getGamepads()` polling API.
    pub(crate) gamepad: crate::gamepad::GamepadSystem,
    /// Per-player state (split-screen ready: Vec holds 1-4 PlayerSlots)
    pub(crate) players: Vec<crate::player_slot::PlayerSlot>,
    /// Screen layout (viewports mapped to players)
    pub(crate) screens: Vec<crate::screen::Screen>,
    /// If Player 1 is using a gamepad (controller-only / console mode),
    /// this holds the gamepad index. None = Player 1 is on keyboard+mouse.
    /// Set when the user presses Play: mouse click = None, gamepad A = Some(idx).
    pub(crate) p1_gamepad: Option<usize>,
    /// Player 1's input and the local seats a trial left with when it hopped
    /// to relaunch itself: read by the lobby frame that fires the launch, then
    /// (more than one seat) by the new world's first play tick
    /// (`local_join::RelaunchSeats`).
    pub(crate) relaunch_seats: Option<crate::local_join::RelaunchSeats>,
    /// Toast notification message + expiry time.
    pub(crate) toast: Option<(String, Instant)>,
    /// Tier 3 S8b P2 — the gas band player 0's blimp showed last frame (`None` off a blimp), so the
    /// low-gas toast fires once, when the band falls to 0.
    pub(crate) blimp_band_seen: Option<u8>,
    /// UX polish sweep Task 2 (2026-07-07) — session-only first-encounter
    /// hint tracker. Deliberately a plain runtime field: NOT in `Save` or
    /// `WorldMeta`, never serialized, resets to empty on every process start.
    /// See `game_loop::Hint` / `GameState::hint_once`.
    pub(crate) hints_shown: std::collections::HashSet<crate::game_loop::Hint>,
    /// Living world Tier 2 S5 — the local seats that have already been told, this
    /// session, that a Commons they walked into passed on from a Plot nobody
    /// came back to (`succession::SATOSHI_PASSED_ON`). Runtime only.
    pub(crate) passed_on_told: std::collections::HashSet<usize>,
    /// Living world Tier 2 S9 — which seats have heard Satoshi's Worn Path and
    /// Blighted Crop lines this world session (`gardener_lines`). Runtime only;
    /// cleared when a world is left.
    pub(crate) gardener_told: crate::gardener_lines::Told,
    /// Living world Tier 3 S1 — what each seat last saw at a Place's edge, its toast clock and
    /// which of Satoshi's three Place lines it has heard (`places_edge`). Runtime only; cleared
    /// when a world is left or changes.
    pub(crate) place_edges: crate::places_edge::Edges,
    /// Living world Tier 3 S2 B5b — how standing shows (`standing_show`): the greetings' cooldown
    /// and the lines over heads, each local seat's memory of the Places for the sign, the Hearths
    /// burning. Runtime only; cleared when a world is left or changes.
    pub(crate) standing_show: crate::standing_show_game::Show,
    /// Phase 7 — first-person viewmodel swing window, per LOCAL player index.
    /// Counts down `SWING_TICKS..=0`; armed to `SWING_TICKS` on the rising edge
    /// of the player's own break/place intent so the held tool swings exactly
    /// like the remote-avatar arm (mirrors `remote_swing`, but for self).
    pub(crate) local_swing: std::collections::HashMap<usize, u32>,
    /// The off-hand's own swing window (left hand), per LOCAL player index: the
    /// same countdown as `local_swing`, armed only by a right-click that routes
    /// to the off-hand (`hands::use_hand` is `Hand::Off`, `hands::swing_hands`).
    pub(crate) local_off_swing: std::collections::HashMap<usize, u32>,
    /// Eating presentation, per LOCAL player index (`eating.rs`): the bite in
    /// progress, drawn in the hand and at the mouth. Presentation only.
    pub(crate) eating: std::collections::HashMap<usize, crate::eating::Eating>,
    /// Local player indices whose held right-click currently routes to the
    /// off-hand, written by the frame path's hand decision each frame it runs
    /// and read by the tick's swing arming. First-person feedback only.
    pub(crate) local_off_use: std::collections::HashSet<usize>,
    /// Off-hand release (slice 5) — local player indices whose held use button
    /// currently raises a shield (the use rule picked a shield hand: nothing else
    /// to use the click on), written by the frame path each frame it runs; the
    /// tick turns it into `PlayerIntent::guarding` and counts the raise
    /// (`PlayerSlot::shield_ticks`). Also suppresses the use swing.
    pub(crate) local_guard: std::collections::HashSet<usize>,
    /// pt1124 (0.2.43) — local player indices whose held use button currently puts
    /// a spyglass to the eye (the raise the use rule picked lifts a spyglass,
    /// `hands::seat_raise`), written by the frame path beside `local_guard`. The
    /// look itself is `spyglass_look`'s.
    pub(crate) local_sight: std::collections::HashSet<usize>,
    /// pt1124 (0.2.43) — each seat's spyglass look (`spyglass::LookState`: the Zoom
    /// key's press and the slot the look began at). Absent = not looking.
    pub(crate) spyglass_look: std::collections::HashMap<usize, crate::spyglass::LookState>,
    /// Each seat's use press, classified once per press and kept until the button is
    /// released (`hands::shield_press`). Absent = the button is up.
    pub(crate) shield_press: std::collections::HashMap<usize, hands::Press>,
    /// Phase 3 (cosmetics) — live sneak signal per LOCAL player index, captured
    /// each tick from the post-gate intent. Read by `local_player_state` to drive
    /// a split-screen peer's CROUCHING flag. `PlayerSlot.input` is vestigial in
    /// this engine (all real input flows through `self.input`/`self.gamepad`
    /// merged by `route_intents`), so the slot can't be read for sneak — this
    /// captured signal is the real one. Lifecycle mirrors `local_swing`.
    pub(crate) local_sneak: std::collections::HashMap<usize, bool>,
    /// Monotonic per-send sequence for the outbound InputPacket.tick. Strictly
    /// increasing across the whole session so the server's replay filter
    /// (`hosted_server.rs` `input.tick <= sp.last_input_tick`) never drops our
    /// input. Must NOT be world_time (which is cyclic 0..23999 and would stall
    /// input for ~20 min after each day-cycle wrap). Only the host's own
    /// loopback goes out with it: a joined `RemoteClient` stamps its own
    /// per-connection sequence, and the prediction records under THAT
    /// (`OwnPrediction::send`) — never under this.
    pub(crate) net_send_seq: u64,
    /// A joiner's prediction of its own body against the server's (Spec 04
    /// §5.3): the inputs sent and not yet applied by the server, and the
    /// camera glide of a small correction. Inert unless `remote_client` is set.
    pub(crate) own_prediction: crate::prediction::OwnPrediction,
    /// Player 0's final (post-gate) intent this tick, stashed by `tick()` for
    /// `network_send_input` to read after the tick completes — so the intent the
    /// client SENDS matches the intent it SIMULATED locally this tick.
    /// Single-local-player-per-machine only (split-screen+LAN multi-local input
    /// fan-out is a separate follow-up).
    pub(crate) net_local_intent: crate::player_intent::PlayerIntent,
    /// Hosted server (when this machine is hosting a LAN game). Cross-platform:
    /// always `None` on wasm (browsers can't host), but the field's presence lets
    /// the shared network methods reference it without per-line cfg gating.
    pub(crate) hosted_server: Option<crate::hosted_server::HostedServer>,
    /// D3 — how single-player runs: standalone (the default) or through a
    /// local, transport-less server (`--solo-hosted`). Injected at
    /// construction ([`GameState::new`]); never a process-global read.
    pub(crate) local_routing: crate::local_routing::LocalRouting,
    /// The room this machine hosts through "Host Game" (gap-audit T2-10, Fray):
    /// set when the world card's "Host" button succeeds, shown in the pause
    /// menu, cleared with `hosted_server`. `None` when not hosting one.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) lan_host: Option<crate::fray_play::HostedRoom>,
    /// Tier 3 S2 (T §7.2) — the host's `standing_deeds` choice (1 to 4), set in the pause-menu
    /// hosting panel (`lan_ui`). Runtime only: nothing the panel offers is saved (it has no other
    /// choices), so this starts at the default 2 in every session. A server policy, never world
    /// state: each tick it is written into the table the Places system runs on (`tick`).
    pub(crate) standing_deeds: u8,
    /// A "Join Game" through Fray (a LAN room or a room code) still finding
    /// its host; `poll_fray` drives it from the lobby.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fray_join: Option<crate::fray_play::PendingJoin>,
    /// A join by a server operator's npub looking for its server, while the lobby shows its
    /// Connecting window; `poll_npub_join` drives it (`game_loop::npub_join`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) npub_join: crate::game_loop::npub_join::NpubJoins,
    /// The Keep the player is joining by its invite (a pasted link or a saved Keep),
    /// until they are seated and it is saved in My Keeps (`poll_keeps`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_keep: Option<crate::keeps::Invite>,
    /// Links tapped outside the game, held until the player is at the menu (`launch_links`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) launch_links: crate::launch_links::LaunchLinks,
    /// The Host button's result message, held until the world goes live: the
    /// world reset clears `toast` and toasts draw only while Playing, so a toast
    /// set at click time was never seen. Delivered on Loading -> Playing.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) entry_toast: crate::lan_host::EntryToast,
    /// Remote client (when this machine has JOINED a server). Cross-platform now
    /// — the browser joins the dedicated WebSocket server through this too.
    pub(crate) remote_client: Option<crate::remote_client::RemoteClient>,
    /// Tier 3 S12a (D11) — the gate event this client holds for the frame boundary: the host's own seat rode
    /// its own world's working arch (`GateTrigger::Own`: a plain local world's cart tick, or a lending host's
    /// outbox), not yet taken (`take_gate_trigger`). A joined client's ride home stays on its
    /// `RemoteClient` (packet 84) until taken. Cleared when the world is left.
    pub(crate) gate_trigger: Option<crate::gates::GateTrigger>,
    /// Tier 3 S12a (D8) — kept after a successful saving leave through a line, until the way home consumes it
    /// (`gate_travel_game`); cleared by a sign-in change, a persona switch, any other join and a cancel.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) transit: Option<crate::gate_travel::Transit>,
    /// Tier 3 S12a (D9, J3b-2) — the Travelling screen: a crossing under way or closed (with why), shown in the
    /// lobby while the Transit stands; `None` once it arrives, goes back, or is closed (`gate_travel_game`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) crossing: Option<crate::gate_travel::Crossing>,
    /// Fix round 2 (R1-M3) — a joined client's one "Ride on to <name>?" prompt and its quiet time
    /// (`gate_travel_game::far_ride_frame`): a ride on leaves only on the player's press.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) far_ride_ask: crate::gate_travel::FarRideAsk,
    /// Tier 3 S12c (fix round 1) — the home line the ride out wrote (its persona's file, the far host and the
    /// row), so the way home checks that world's identity and spends only that row. Read only while the
    /// Transit it was written with stands.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) transit_line: Option<crate::home_lines::Kept>,
    /// Tier 3 S12a (J3b-2) — a press on the Travelling screen, acted on at the next frame boundary.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) travel_press: Option<crate::gate_travel_ui::TravelPress>,
    /// Tier 3 S12a (D8), S11b (S12a-09), S12c — the world the way home (or Go back) queued to reopen: its open
    /// must find a save there, never make a fresh world; once open the rider arrives in a cart and the home
    /// line is spent. Carried with the queued load and taken by `begin_load` at every load (a failed open
    /// drops it unspent), or dropped with a superseded or timed-out queued load.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) way_home_load: Option<crate::gate_travel_game::WayHomeLoad>,
    /// Tier 3 S12a (D13) — the open arch window's view: (keystone, view, when read). Read on open, after a
    /// change and every two seconds (the lamp reads the household files and the book).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) arch_view: Option<(crate::gates::Cell, crate::gate_travel_ui::ArchView, web_time::Instant)>,
    /// Tier 3 S12a (J4) — the files the host's own Signal Lamp reads (the household, the book, Signet's
    /// blocks), kept up to two seconds and while the sign-in is the same; the in-memory side (layout, working
    /// arch, guests, screen seats) is asked every tick (`GameState::own_lamp_looks`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) lamp_reads: Option<crate::gate_travel_game::LampReads>,
    /// Online play by contact — the host-side rendezvous, while hosting online.
    /// `Some` only between "Host online" succeeding and leaving the world.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) online_host: Option<crate::online_host::OnlineHost>,
    /// A join in progress, with the instant it started (the 8 s deadline is
    /// measured from there, not from a wall clock).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) online_join: Option<(crate::online_join::OnlineJoin, Instant)>,
    /// World handover: the one session this machine is part of. Not cleared
    /// by leaving the world — a recipient past consent holds its own
    /// connection; a source session is aborted before its world goes
    /// (`handover_on_leave`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) handover: Option<crate::handover_game::Handover>,
    /// Imported personal identity selected at world load, latched for saves.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) local_personal: Option<crate::progression::GameplayBinding>,
    /// Non-admitted scope retry provenance, reset at world entry and exit.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) gameplay_preparation: Option<crate::gameplay_preparation::ScopePreparation>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) gameplay_preparation_generation: u64,
    /// The host this joined client verified at join (online play's verified
    /// answer and its runtime). `None` for a join that verified no host.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) joined_host: Option<crate::handover::live::recipient::JoinedHost>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) joined_continuation: Option<crate::handover::live::continuation::Resolved>,
    /// The host this client joined has paused play for a handover.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) host_paused: bool,
    /// A handover window button clicked this frame, acted on by the next
    /// `poll_handover`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) handover_click: Option<crate::handover_game::UiAction>,
    /// When the consent window first showed (L7: its buttons arm later).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) handover_consent_shown: Option<web_time::Instant>,
    /// When an offer to hand a world over was last declined here, or cancelled by the host before
    /// it was answered (`handover_game::offer_quiet`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) handover_offer_closed: Option<web_time::Instant>,
    /// CP12 (CP10 review MEDIUM-1): the one exit function (`exit_app`) let
    /// the process end; the event loop exits after this frame.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) exit_now: bool,
    /// Tests: how many times the exit function ran.
    #[cfg(test)]
    pub(crate) exit_calls: u32,
    /// Tests: the "Play again" tokens recorded, in order (`note_trial_started`).
    #[cfg(test)]
    pub(crate) trials_started: Vec<&'static str>,
    /// Tests: one lobby action, in place of the egui pointer.
    #[cfg(test)]
    pub(crate) test_menu_action: Option<crate::menu::MenuAction>,
    /// Tests (Tier 3 S12a J3b-2): the network edges of an online join, stood in for. `test_prep` is the result
    /// the preparation worker hands back (in place of `bind_and_gather`'s router and STUN asks); `test_relay`
    /// the rendezvous relay a join is started on (in place of the settings' relays); `test_join_keys` the key
    /// a join's challenge is signed with (in place of the bunker), through the real seat checks.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_prep: Option<Result<crate::online_prep::OnlinePrep, String>>,
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_relay: Option<Box<dyn crate::rendezvous::relay_client::RendezvousRelay>>,
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_join_keys: Option<nostr::Keys>,
    /// Tests (S11b G3b, R19(1)): Host Game opens its Fray room on loopback, LAN only (no relays, no STUN).
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_fray_loopback: bool,
    /// Tests (S11b G3b, R19(1)): every text put on the clipboard, in order.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_copied: Vec<String>,
    /// Tests: one HUD dialog click, in place of the egui pointer.
    #[cfg(test)]
    pub(crate) test_hud_click: Option<crate::handover_game::TestHudClick>,
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) handover_fixture: Option<crate::handover_game::Fixture>,
    /// The socket/router/attestation preparation running on a worker thread.
    /// Nothing about playing online blocks a frame; this is where the waiting
    /// happens.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) online_prep: Option<crate::online_prep::PendingPrep>,
    /// The router mapping, renewed hourly and released when hosting stops.
    /// Every call into the router is a SOAP round-trip, so the keeper owns a
    /// worker thread and the tick only decides *whether* it is time.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) upnp_lease: Option<crate::online_prep::LeaseKeeper>,
    /// Whether `/online` has the in-game Online panel open.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) show_online_panel: bool,
    /// A world the online paths want entered on the next lobby frame — the
    /// worker finishes outside the menu's borrow, so the transition is staged
    /// here rather than driven from `poll_online`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_online_world: Option<String>,
    /// Set when the contacts mirror has been rewritten, so the lobby re-reads
    /// the book instead of showing a stale Friends column.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) contacts_dirty: bool,
    /// Tier 3 S10a: notices a sign-in or sign-out (polled in `poll_online`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) persona_watch: crate::persona_store::PersonaWatch,
    /// Tier 3 S10a: follows the household (a claim, an approval, a revoke) while the game runs.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) household_watch: crate::persona_gate::HouseholdWatch,
    /// Guardian copy (GC-1): the signed-in seat's own chat, batched for the guardian's key.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) guardian_copy: crate::guardian_copy::Copier,
    /// Tier 3 S10a review fix D-R13: the sign-in generation last looked at. A sign-out, a new
    /// pairing or a restore (from the lobby too, which the household watch does not see) asks every
    /// join, visit and preparation again.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) seen_sign_in: u64,
    /// Tier 3 S10a (G3b-1): who was at the screen, to hide the chat history when the seats change.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) chat_seats: crate::chat_rules::SeatsSeen,
    /// Tier 3 S10 decision 12: the names the signed-in persona knows, for the look-alike warning on
    /// the surfaces drawn every frame (the in-world inspector, the operator roster).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) known_names: crate::look_alike::KnownCache,
    /// Text to put on the clipboard at the next egui pass. Copying needs the
    /// egui context, which the dispatch sites do not have.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_clipboard: Option<String>,
    /// Latest Operator Console snapshot received from a server we operate (Spec B
    /// task 7). Set only for the verified operator; drives the in-game Operator
    /// panel. Native — the console read-model + panel are native-only.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) operator_snapshot: Option<crate::console_snapshot::ConsoleSnapshot>,
    /// Native custom-skin upload (Phase 4) — the in-flight OS PNG picker.
    /// `Some` while an Open-PNG dialog is showing/reading on its worker thread;
    /// `update_and_render` drains its `FileDialogResult` each frame (decode →
    /// new wardrobe entry + equip) and clears it. Mirrors the WASM `skin_pick_slot`,
    /// and the double-open guard (only spawn when `None`) keeps it to one dialog
    /// at a time.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_skin_dialog:
        Option<std::sync::mpsc::Receiver<crate::native_file_dialog::FileDialogResult>>,
    /// Native skin EXPORT — the in-flight OS Save-PNG dialog. Separate from
    /// `pending_skin_dialog` (which is the upload/open picker) so a save result
    /// can't be mistaken for an open result. Drained in `update_and_render`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_skin_save_dialog:
        Option<std::sync::mpsc::Receiver<crate::native_file_dialog::FileDialogResult>>,
    /// Campaign G — the in-flight OS ghost export/import dialog (`.axeghost`).
    /// One slot for both directions: the result variants (`GhostSaved` vs
    /// `GhostJson`) disambiguate. Drained in `update_and_render`.
    /// Tier 3 S11 H3b-2 — the Plan file actions: the world visit, what a picker's worker sees, the picker in flight.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) plan_files: crate::plan_file_game::PlanFiles,
    /// Tier 3 S9-3 — the Great Works windows' world visit and opening counter (`works_game`).
    pub(crate) works_windows: crate::works_game::WorksWindows,
    /// Tier 3 S11 H4 (decision 11) — the host's `plans_from_outside`: who may open a Plan file or draw from
    /// their folio here. A runtime choice set on the hosting panel (default `anyone` on a home host), never
    /// world state; handed to the world's authority each tick as `standing_deeds` is.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) plans_from_outside: crate::plans_from_outside::PlansFromOutside,
    /// Tier 3 S11 H4 (decision 12) — the last good list of this world's `refused-marks.txt`, read again at
    /// every action (`GameState::outside_now`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) refused_marks: crate::refused_marks::Kept,
    /// Tier 3 S11 H4 — what the host typed in the hosting panel's refused-marks box, and the line it was told.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) refuse_draft: (String, Option<&'static str>),
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_ghost_dialog:
        Option<std::sync::mpsc::Receiver<crate::native_file_dialog::FileDialogResult>>,
    /// Native Minecraft import — the in-flight worker (3 blocking Mojang GETs).
    /// `Some` while a username/UUID lookup is running on its worker thread;
    /// `update_and_render` drains the single `McImportOutcome` each frame and
    /// clears it. Mirrors the WASM `skin_mc_import_slot`. Native-only — the web
    /// path goes through the `/mc-skin` proxy fetch (`skin_mc_import_slot`).
    ///
    /// The tuple carries `(mc_import_token at kick, target, receiver)`: the
    /// `target` (None = new import, Some(id) = refresh that entry) travels WITH
    /// the request rather than in a shared field, so an interleaved import +
    /// refresh can never write a downloaded skin onto the wrong entry. The token
    /// is checked at drain — a stale (superseded/cancelled) result is discarded.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_mc_import: Option<(
        u32,
        Option<crate::skin_wardrobe::SkinId>,
        std::sync::mpsc::Receiver<crate::mc_import::McImportOutcome>,
    )>,
    /// Remote player positions received from the server (avatars to render).
    /// Cross-platform — the browser renders other players when joined.
    pub(crate) peer_sounds: crate::game_sounds::PeerSounds,
    pub(crate) remote_players: Vec<crate::protocol::PlayerState>,
    /// Tier 3 S8g-2 — the other players' ropes as the last valid `player_ropes` list said
    /// (`rope_wire::intake`, on the joined path and the host loopback alike).
    pub(crate) peer_ropes: crate::rope_wire::PeerRopeView,
    /// Each invalid rope kind on the host loopback is logged once.
    pub(crate) host_rope_log: crate::rope_wire::IntakeLog,
    /// Swing-window ticks remaining per remote player (player_index ->
    /// remaining). Drives the right-arm mine/place swing on remote avatars;
    /// set to SWING_TICKS on a rising SWINGING-flag edge, decremented toward 0.
    pub(crate) remote_swing: std::collections::HashMap<u32, u32>,
    /// Server-broadcast dropped items (death-drops phase 2b), keyed by wire
    /// ProtocolId. Render-only ghosts fed from StateUpdate entity diffs when
    /// joined to a server; pickup is server-authoritative (InventoryGrant).
    /// Cross-platform — the browser renders server loot when joined.
    pub(crate) remote_items: crate::remote_entities::RemoteItems,
    /// Server-broadcast projectiles in flight (MP-A3, v67) — a dedicated
    /// server's dispenser arrows. Render-only; the server's sim flies them,
    /// lands the hit and despawns them.
    pub(crate) remote_projectiles: crate::remote_entities::RemoteProjectiles,
    /// MP-D2a — the server's mobs and carts, mirrored for a joiner from the
    /// StateUpdate entity diff (render-only, in its own ECS; this client runs
    /// no mobs of its own while joined). Empty unless joined.
    pub(crate) remote_mobs: crate::remote_mobs::RemoteMobs,
    /// MP-D2a — when the mirror was last advanced (its per-frame glide).
    pub(crate) remote_mobs_clock: Option<web_time::Instant>,
    /// MP-D2a — a joiner's own health is the server's: the client-owned
    /// changes it reports and has not seen acknowledged (`health_sync`).
    pub(crate) own_health: crate::health_sync::OwnHealth,
    /// MP-D2b — a joiner's swings and right-clicks on the server's mobs that
    /// await the server's `InteractOutcome` (`joiner_actions`). Empty unless
    /// joined.
    pub(crate) joiner_actions: crate::joiner_actions::JoinerActions,
    /// Tier 3 S6b-1 (B6) — seat 0's take of a plaque's Plan when joined (`plan_take_client`): the copy record
    /// and the bodies its takes wrote that wait for an answer. Outlives a connection. Native only.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) plan_takes: crate::plan_take_client::PlanTakes,
    /// Tier 3 S6b-2 (§5.3) — seat 0's joined build records (`plan_build_client`). Native only.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) plan_builds_client: crate::plan_build_client::PlanBuildsClient,
    /// Tier 3 S6b-2 (§11) — seat 0's joined Auto on the Plan Build panel (`plan_build_panel`). Native only.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) joined_build: crate::plan_build_panel::JoinedBuildPanel,
    /// C3c-1-fix (M-4) — a joiner's records of its recent block-edit uses
    /// (what each spent and what of its product landed), so a use the server
    /// refuses is undone from them (`use_edits::SentUses`). Empty unless
    /// joined.
    pub(crate) sent_uses: crate::use_edits::SentUses,
    /// Block changes made this tick, to be sent to the server. Cross-platform so
    /// `network_send_input` can drain it on both targets. NOTE: the ~30 push
    /// sites stay native-gated for now, so a browser joiner does not yet
    /// propagate its OWN edits to the server (v1 limitation L-web-edit).
    /// C3a-fix-1 — with the order stamp of the first (the ops logged before
    /// it go ahead of the input) and each edit's hotbar slot and hand
    /// (`window_ops::PendingEdits`).
    pub(crate) pending_block_changes: crate::window_ops::PendingEdits,
    /// C3a-fix-1 — the server's window-event carriers (outcomes, grants,
    /// armour wear) not applied yet, with the acknowledgement that ends the
    /// requests' claims: applied in arrival order, never while edits wait to
    /// be sent (`GameState::apply_window_inbox`).
    pub(crate) window_inbox: crate::window_events::WindowInbox,
    /// C1 — the cells this JOINED client's survival break arm mined since its
    /// last input, with the tool each was mined with (`InputPacket.mined`):
    /// the server yields a joiner's breaks and grants the drops.
    pub(crate) pending_mined: Vec<crate::protocol::MinedBlock>,
    /// Touch input — virtual joystick + action buttons (web AND Android).
    ///
    /// Unconditional rather than `cfg`-gated: every call site branches on the
    /// `touch_input::TOUCH_PLATFORM` const, so the field must exist on every
    /// target for them to compile. On desktop nothing ever writes to it.
    pub(crate) touch: crate::touch_input::TouchInput,
    /// One continuous run of play. Drives the debug HUD and bounded control deltas.
    pub(crate) play_timing: crate::play_timing::PlayTiming,
    /// Auto-quality governor (Spec 03 §10.3): the temporary offset below the
    /// player's graphics values. Never persisted; see `quality_governor`.
    pub(crate) governor: crate::quality_governor::Governor,
    /// The display's refresh rate (millihertz) as last read from the window,
    /// and when; re-read every couple of seconds (the window may move monitors).
    pub(crate) display_refresh: (Option<u32>, Option<Instant>),
    /// Last rendered menu/pause frame — throttles the lightweight lobby screens
    /// to ~20 fps so an idle lobby doesn't spin the GPU at full display rate.
    pub(crate) last_menu_frame: Option<Instant>,
    /// Deepslate Reserve snapshot (Spec 16). Defaults to
    /// `synthetic_default` and updates from incoming `StateUpdatePacket`
    /// frames so the client always has a current value for HUD + future
    /// chunk-gen variant selection. Set on every network state-update tick.
    pub(crate) reserve: crate::reserve::ReserveState,
    /// Living-world bloom (spec 2026-11-08 §1): how alive each region near the
    /// local players is. Presentation only; ticked once per logical tick in
    /// every client mode and reset when a world is entered.
    pub(crate) bloom: crate::bloom::BloomField,
    /// Living world S5 (spec §5): this session's counters and the container
    /// stock, for the grown-up panel. Runtime only; reset with the world.
    pub(crate) tally: crate::tally::Tally,
    pub(crate) tally_stock: crate::tally::StockMeter,
    /// Living world S3 — a joiner has asked the authority to hold the feast at
    /// this cell: toast "The Feast of X, N guests." when the table is seen to
    /// become a marker, until the instant (`feast_client`).
    pub(crate) feast_toast: Option<((i32, i32, i32), Instant)>,
    /// Living-world presentation: the shader clock and the ambient sound timers
    /// (`bloom::present`).
    pub(crate) bloom_present: crate::bloom::present::BloomPresent,
    /// Fund-the-Reserve dialog state (Spec 16 Phase 5). `Some` while the
    /// dialog is open; `None` when closed. Opened by clicking the
    /// "Fund the Reserve" button in the F3 gauge.
    pub(crate) fund_dialog: Option<crate::hud_ui::FundDialogState>,
    /// Server-wide sats-flow policy (Spec 19 follow-on). Single instance on
    /// alpha; per-server config when multi-server lands. All sats payouts
    /// route through `economy::apply_sats_payout` with this policy +
    /// per-player Charter flag. See `docs/vision/sat-flow-and-economy-loops.md`.
    pub(crate) sats_policy: crate::economy::ServerSatsPolicy,
    /// Spawn-location preference for the next world load. Set by the menu
    /// when the player picks Load/Create; applied AFTER
    /// `chunk_stream::initial_load` runs so the override sees the saved
    /// player position as its reference. Cleared back to `Default` once
    /// applied so a later in-game reload doesn't re-teleport.
    pub(crate) pending_spawn_pref: crate::spawn_pref::SpawnPref,
    /// Where the host placed us in a joined session (`JoinAccept` spawn, T2-9).
    /// Set by the join gate just before `begin_load`, which moves player 0
    /// there and builds the load queue around it. `None` otherwise.
    pub(crate) pending_join_spawn: Option<glam::Vec3>,
    /// B2a — the chunks a joined session's server pushes: applied in order
    /// with its block changes, lit and meshed a few columns a frame, never
    /// generated over or evicted, acknowledged on every input
    /// (`chunk_intake`). Idle unless `remote_client` is set.
    pub(crate) chunk_intake: crate::chunk_intake::ChunkIntake,
    /// B2a — a joined session's loading screen waits until the 3×3 columns
    /// round this one (its spawn column) are pushed, or until the deadline.
    /// `None` outside that wait.
    pub(crate) join_ring_wait: Option<((i32, i32), web_time::Instant)>,
    /// B2a review — a joined session whose terrain generator differs from
    /// the host's (`JoinedWorld::worldgen_mismatch_notice`) generates NOTHING
    /// itself: it shows only the columns the server pushes (which is every
    /// column within the push radius), never its own wrong terrain.
    pub(crate) joined_push_only: bool,
    /// One-shot: the next `begin_load` is a RESUME whose world + players were
    /// already restored (the WASM poll branch unpacks the IndexedDB blob and
    /// restores everything before entering `GameMode::Loading`). Gates
    /// `begin_load`'s FRESH-world setup — without it the WASM resume fell into
    /// FRESH (the sync `save::load_world` is a stub Err on wasm32) and had its
    /// restored position reset + Workshop/Test-Lab kit re-dumped on every PWA
    /// reload. `take()`-consumed by `begin_load`; never set on native (the
    /// sync load succeeds there, so the SAVE branch runs regardless).
    pub(crate) world_preloaded: bool,
    /// Spec 40 (The Workshop) — one-shot: set when the Lobby "Reset Workshop"
    /// button is confirmed. After the Workshop world finishes loading, the room
    /// is wiped back to the void floor (blocks + in-progress projects) while the
    /// in-memory reskin/reshape catalogue is KEPT (it is not in world.dat), then an
    /// autosave persists the cleared room. Cleared once applied.
    pub(crate) pending_workshop_reset: bool,
    /// Stash Column (Prague) — one-shot: armed when "Play" is hit on a scenario
    /// card. The PlayScenario handler creates + enters a fresh per-def arena
    /// world; this carries the def so it's installed (provision + arm the runner)
    /// on the FIRST play tick, once the arena world is fully loaded + players
    /// spawned (same hook as `pending_workshop_reset`). `take()`-consumed once.
    pub(crate) pending_scenario_launch: Option<crate::scenario::PendingScenarioLaunch>,
    /// The running scenario was installed by the fresh-world arena launch (not
    /// by the in-world `/scenario` overlay). Only then may it set the bloom
    /// tempo (`ScenarioTuning::bloom_time_scale`); the player's own world never
    /// has its tempo changed by a trial. Cleared on any world change.
    pub(crate) scenario_fresh_arena: bool,
    /// Where the player stood when the fresh trial arena was laid: the origin
    /// its offsets (fills, Place areas) are relative to, kept so a retry lays
    /// them in the same place. `None` outside a fresh arena.
    pub(crate) arena_spawn: Option<glam::Vec3>,
    /// Trials island (§C.3): the visit in progress while the island world is
    /// up (`trials_island_flow`); `None` anywhere else. Cleared by `leave_world`.
    pub(crate) island: Option<crate::trials_island_flow::IslandVisit>,
    /// A trial launched from an island doorway: its end card's "Back to
    /// Trials" returns there. Set after the hop's `leave_world`; any other
    /// leave clears it, so "Back to menu" still goes to the lobby.
    pub(crate) island_return: Option<crate::trials_island_flow::IslandReturn>,
    /// The doorway the next island visit puts the player at (back from its trial).
    pub(crate) island_arrival: Option<String>,
    /// The Challenge end card for the run in progress (`trials_loop`): closed
    /// by "Keep playing", and its Next and fresh unlocks. Reset when a
    /// scenario starts or the world changes.
    pub(crate) trial_end: crate::trials_loop::EndCard,
    /// Stash Column (Prague) — one-shot: the bytes of a skin override-set adopted
    /// from the lobby (the override registry lives on a World, so it can't apply
    /// in the menu). Applied to the next world the player enters on the first play
    /// tick, then the textures rebuild + chunks re-mesh. `take()`-consumed once.
    pub(crate) pending_skin_adopt: Option<Vec<u8>>,
    /// F1: the live "my look" model. The local player's avatar (and first-person
    /// hand) is rendered from THIS — apply = write_avatar_skin(skin_rgba()).
    /// Upload sets Rgba64; Reset sets default(). Cross-platform so the descriptor
    /// + apply path stay identical on native and WASM.
    pub(crate) local_cosmetic: crate::cosmetics::CosmeticDescriptor,
    /// Phase 1c: the player's avatar-skin wardrobe (many named skins). The
    /// equipped entry derives `local_cosmetic` via `active_descriptor()`, so the
    /// renderer + wire stay unchanged. Per-identity, like cosmetics (no WorldSave).
    pub(crate) skin_wardrobe: crate::skin_wardrobe::SkinWardrobe,
    /// True once the wardrobe has been loaded for the current session/world
    /// (native: disk; web: async). Prevents re-loading over session edits.
    pub(crate) wardrobe_loaded: bool,
    /// UI state for the "Your look" panel (preview thumbnail + status). Holds
    /// presentation only; the applied pixels live in `local_cosmetic`.
    pub(crate) skin_panel: crate::menu::SkinPanelState,
    /// In-world avatar paint session — `Some` only while a Workshop mannequin is
    /// blown up + being painted (Skin painting in the Workshop). Transient; never
    /// serialized.
    pub(crate) skin_paint: Option<SkinPaintSession>,
    /// "Your look → Edit/New" hand-off: the wardrobe entry + its seeded 64×64×4
    /// RGBA the Workshop painter should open on. Consumed on the first Workshop
    /// frame (auto-inflates the mannequin locked on this entry). Transient.
    pub(crate) pending_skin_paint: Option<(crate::skin_wardrobe::SkinId, Vec<u8>)>,
    /// One-shot: the pause-overlay "Your look → Edit/New" routed us to the menu to
    /// re-enter the Workshop. The menu handler fires `EnterWorkshop` once, then
    /// clears this, reusing the world-load machinery for both native + wasm.
    pub(crate) pending_workshop_for_skin: bool,
    /// The kind of world that is live right now: set at the Loading → Playing
    /// hand-off, taken by `leave_world`. `None` = no world (lobby, splash,
    /// mid-load, after a discard) — which is what stops the close button
    /// saving a phantom or discarded world. See `world_exit`.
    pub(crate) live_world: Option<crate::world_exit::WorldKind>,
    /// What this session's saves have left the crash-recovery autosave
    /// guarding — a failed save, an autosave open, a failed close-save — so a
    /// "Quit without saving" or a second close keeps it (`world_exit`).
    pub(crate) session_saves: crate::world_exit::SessionSaves,
    /// The autosave being written on another thread, if one is. Above `world_session`, so
    /// that dropping the game waits for the save before letting go of the world.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) background_save: Option<crate::background_save::Running>,
    /// Held while a world of this machine's own is open: taken by `begin_load`, let go by
    /// `leave_world`. Empty in the lobby and in a joined session.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) world_session: crate::world_session::WorldSession,
    #[cfg(target_arch = "wasm32")]
    pub(crate) web_save: crate::web_save::WebSave<crate::web_save::AfterLeave>,
    /// Local revision from the same read as this visit's world. Older
    /// archives use their bytes until the first successful save.
    #[cfg(target_arch = "wasm32")]
    pub(crate) web_revision: wasm_bindgen::JsValue,
    /// One-shot menu action fired on the lobby's next frame — an in-world
    /// arena launch (J board / `/scenario`) leaves the world and then runs the
    /// Trials menu's own `PlayScenario` path through this. Stamped with when
    /// it was queued, so a web lobby whose list never loads gives up on it
    /// (`world_exit::queued_launch_step`).
    pub(crate) pending_menu_action: Option<(crate::menu::MenuAction, web_time::Instant)>,
    /// Host-side `/we` cells still to broadcast, drained into successive
    /// StateUpdates (`worldedit::REGION_BROADCAST_BATCH` per tick).
    pub(crate) region_broadcast_queue: crate::worldedit::RegionBroadcastQueue,
    /// True for each frame the Workshop avatar-paint left-click is held — so a
    /// stroke snapshots undo exactly once on its rising edge.
    pub(crate) workshop_paint_stroke_active: bool,
    /// Export help panel ("how to wear this in Minecraft") visibility + whether
    /// the exported skin was unsaved (adds the "save first" tip). Cross-platform.
    pub(crate) export_help_open: bool,
    pub(crate) export_help_unsaved: bool,
    /// Arm model of the skin that was just exported, so step 3 of the help can
    /// name the ONE button to press on minecraft.net instead of offering both.
    pub(crate) export_help_arm: crate::skin_uv::ArmModel,
    /// UI state for the Graphics settings panel (Spec 39). Open/closed only;
    /// the dial values live in `graphics`.
    pub(crate) settings_panel: crate::menu::SettingsPanelState,
    /// The lobby's "Relays" window (opened from the lobby header or the
    /// sign-in dialog). The list itself lives in `graphics.online_relays`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) lobby_relays_ui: crate::relays_ui::RelaysUiState,
    /// Async hand-off slot for the skin file picker. The picker future writes
    /// its result here, tagged with the `skin_pick_token` generation it was
    /// started under; the main loop drains it each frame and DISCARDS a stale
    /// result (one whose token no longer matches), so a late-resolving pick
    /// can't clobber a Reset/Back the player did while it was in flight (WASM
    /// only — upload + Stash are a PWA feature, mirroring cloud-save).
    #[cfg(target_arch = "wasm32")]
    pub(crate) skin_pick_slot:
        std::rc::Rc<std::cell::RefCell<Option<(u32, Result<Vec<u8>, String>)>>>,
    /// Campaign G — the in-flight browser `.axeghost` pick (WASM). No token:
    /// the only consumer is the rival store, and a late import landing is
    /// harmless (it just sets the rival). Drained in `update_and_render`.
    #[cfg(target_arch = "wasm32")]
    pub(crate) ghost_pick_slot:
        std::rc::Rc<std::cell::RefCell<Option<Result<Vec<u8>, String>>>>,
    /// Generation counter for the in-flight skin pick (FIX 1). Bumped when a
    /// pick is started AND whenever the player does something else (Reset/Back)
    /// — so any pick still resolving against an old token is ignored on drain.
    #[cfg(target_arch = "wasm32")]
    pub(crate) skin_pick_token: u32,
    /// Async hand-off for the on-enter skin-wardrobe load (WASM). Outer Option =
    /// "a load completed this frame"; inner = the payload (blob, or a legacy
    /// single-skin PNG to migrate), or None if nothing stored.
    #[cfg(target_arch = "wasm32")]
    pub(crate) skin_wb_load_slot:
        std::rc::Rc<std::cell::RefCell<Option<Option<crate::game_loop::SkinWbPayload>>>>,
    /// Async hand-off for a Minecraft skin import (WASM). The fetch task writes
    /// `(mc_import_token at kick, target, outcome)` here; the frame-top drain
    /// consumes it. `target` (None = new import, Some(id) = refresh of that
    /// entry) travels WITH the result so a late import can't land on the wrong
    /// entry; the token is checked so a stale (superseded/cancelled) result is
    /// dropped. Mirrors the native `pending_mc_import` tuple.
    #[cfg(target_arch = "wasm32")]
    pub(crate) skin_mc_import_slot: std::rc::Rc<
        std::cell::RefCell<
            Option<(
                u32,
                Option<crate::skin_wardrobe::SkinId>,
                crate::mc_import::McImportOutcome,
            )>,
        >,
    >,
    /// Generation counter for the in-flight Minecraft import/refresh. Bumped on
    /// EVERY kick, and whenever an in-flight request is invalidated (Cancel /
    /// panel close). The kick-time value rides inside the async payload; at drain
    /// a result whose token != this is DISCARDED, so it can't overwrite (and
    /// persist) the wrong wardrobe entry. Cross-platform (native + web share the
    /// discard rule). Mirrors the `skin_pick_token` pattern.
    ///
    /// An `Rc<Cell<u32>>` rather than a plain `u32` so the WASM proxy-fetch
    /// future can hold a clone (the "live token") and read it back when it
    /// resolves: a superseded fetch (its captured kick-token no longer equals
    /// the live value) becomes a NO-OP write instead of clobbering a newer
    /// kick's result. This mirrors native's drop-on-supersede (where Cancel /
    /// reopen drops the worker `Receiver`), closing the web-only race where a
    /// slow fetch overwrote a fast one and hung the spinner. Native only ever
    /// reads `.get()` (the worker thread carries a copied `u32` in its tuple).
    pub(crate) mc_import_token: std::rc::Rc<std::cell::Cell<u32>>,
    /// Exhibits (Creator Gallery) — async hand-off for decoded exhibit images,
    /// shape `(tex id, width, height, RGBA)`. Native
    /// uploads directly (stays empty); WASM fetch tasks push here, drained each
    /// frame into `Renderer::upload_painting_image`.
    pub(crate) exhibit_art_slot:
        std::rc::Rc<std::cell::RefCell<Vec<(u64, u32, u32, Vec<u8>)>>>,
    /// True once the current world's exhibit quads have been built + images
    /// requested, so the loader fires exactly once per world visit. Cleared when a
    /// world with no exhibits loads.
    pub(crate) exhibit_art_requested: bool,
    /// Exhibit images that travelled inside the loaded `.axeworld` archive
    /// (#127). The WASM load path captures `unpack_world`'s images here; WASM
    /// `request_exhibit_art` decodes them in preference to the same-origin
    /// `/exhibits/<ref>` fetch, so a file-imported / locally-saved gallery world
    /// renders its art without a server route. Native uses the on-disk
    /// `exhibits/` folder, so this is WASM-only.
    #[cfg(target_arch = "wasm32")]
    pub(crate) pending_exhibit_images: Vec<crate::world_archive::ExhibitImage>,
    /// Real decoded image aspect (pixel width / height) per exhibit texture id,
    /// learned as each image decodes. `build_exhibit_quads` consults it so art is
    /// hung at the image's TRUE shape (fit within the artist's size box), never
    /// stretched to a hand-typed width×height. Empty until the first decode;
    /// cleared on world change. Native fills it synchronously; WASM as fetches land.
    pub(crate) exhibit_tex_aspect: std::collections::HashMap<u64, f32>,
    /// Spec 40 Phase D3 — async Beacon browse/following/adopt results, drained
    /// each frame in update_and_render (PWA-only), mirroring the skin slots.
    /// Browse: numbered redesign rows for `world.beacon_browse_cache`.
    #[cfg(target_arch = "wasm32")]
    pub(crate) beacon_browse_slot:
        std::rc::Rc<std::cell::RefCell<Option<Result<Vec<crate::world::BrowseEntry>, String>>>>,
    /// Spec 40 Phase D3 — async result of `/ws following` (npub strings, display-ready).
    #[cfg(target_arch = "wasm32")]
    pub(crate) beacon_following_slot:
        std::rc::Rc<std::cell::RefCell<Option<Result<Vec<String>, String>>>>,
    /// Spec 40 Phase D3 — async result of `/ws adopt <n>` download (raw blob bytes).
    #[cfg(target_arch = "wasm32")]
    pub(crate) beacon_adopt_slot:
        std::rc::Rc<std::cell::RefCell<Option<Result<Vec<u8>, String>>>>,
    /// True once the player has uploaded or reset their skin this session, so
    /// a slow in-flight Stash load (kicked off at world entry) can't land late
    /// and silently revert their choice. Reset per page-load (a fresh session
    /// re-reads the saved skin).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) skin_user_acted: bool,
    /// Phase 3 (cosmetics) — true once the per-player tint variants have been
    /// seeded into skin-array layers 1.. (layer 0 is the local/panel player's
    /// own skin, owned by Phase 2). One-time guard so split-screen players each
    /// wear a distinct tinted-default skin (player 1 → layer 1, player 2 →
    /// layer 2, …). Native-only: split-screen doesn't exist on WASM, where
    /// layers 1.. are never sampled.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) skin_tints_seeded: bool,

    /// Active challenge scenario (Goal 1 scenario runner). `Some` ⇒ a scenario
    /// is running; drives the timer/score HUD + end screen, gates gameplay
    /// input when ended, and is cleared on world change. NOT a `GameMode`
    /// variant by design (avoids exhaustive-match surgery). See `scenario.rs`.
    pub(crate) scenario: Option<crate::scenario::ScenarioState>,
    /// Kiosk / showcase config (Spec 2026-06-19 §8 Phase 2). Disabled in normal
    /// play. (The web kiosk that once read it from the page left with the web join.)
    pub(crate) showcase: crate::showcase::ShowcaseConfig,
    /// The visiting guest's personal basket — EPHEMERAL (never saved).
    pub(crate) basket: crate::showcase::Basket,
    /// True once the visitor has exited inside a showcase: the terminal exit
    /// screen is up and there is no path back to the lobby (Spec §10). A flag, not
    /// a `GameMode` variant (avoids exhaustive-match surgery; same as `scenario`).
    pub(crate) showcase_exited: bool,
    /// One-shot: a kiosk left-click this frame requests a collect, consumed in the
    /// per-player raycast block (which has the eye + look ray). Cleared when taken.
    pub(crate) collect_requested: bool,
}

impl GameState {
    /// The ONLY sanctioned way to change the world's play mode. Keeps the
    /// `is_creative` projection in lock-step so the ~130 read sites stay valid.
    pub fn set_play_mode(&mut self, mode: crate::play_mode::PlayMode) {
        self.play_mode = mode;
        self.is_creative = mode.is_creative();
        // Tier 3 T §11.1, S2 (§7.2) — the Places flag follows at once too: the tick writes it at its
        // start, so a frame action between a switch and the next fixed tick (a Feast Table, a Shelf)
        // would otherwise judge its deed in the old mode.
        self.world.places.creative = mode.is_creative();
        // The creative exemption follows at once (the death loop keeps it every
        // tick), so no hit lands between a switch and the next tick. It never
        // revives a dead body (`keep_creative_whole`).
        for p in &mut self.players {
            if mode.is_creative() {
                p.combat.keep_creative_whole();
            } else {
                p.combat.leave_creative();
            }
            // Tier 3 S8g — Spectator holds no grapple rope.
            if mode == crate::play_mode::PlayMode::Spectator {
                p.let_go_grapple();
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn set_status(msg: &str) {
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("status"))
        {
            el.set_text_content(Some(msg));
        }
    }

    async fn new(window: Arc<Window>, local_routing: crate::local_routing::LocalRouting) -> Self {
        Self::new_inner(Some(window), (0, 0), local_routing).await
    }

    /// Headless GameState harness (2026-07-11) — the full game (world, chunks,
    /// ticks, input dispatch, ECS, egui UI logic) with no display server. The
    /// renderer is `Renderer::new_headless` (real GPU preferred; needs an
    /// adapter that can hold the 506-layer block atlas), the window is
    /// `GameWindow::Headless`, and every surface paint is skipped. Used by
    /// `test_game_harness.rs`; native-only. (Test-gated with it — widen the
    /// cfg when a non-test flow, e.g. screenshot tooling, adopts it.)
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) async fn new_headless(width: u32, height: u32) -> Self {
        Self::new_headless_routed(width, height, crate::local_routing::LocalRouting::Standalone).await
    }

    /// [`Self::new_headless`] with an injected single-player routing option. Also the scripted rider's
    /// client (test tooling, feature `scripted-rider`, never in a player build).
    #[cfg(all(any(test, feature = "scripted-rider"), not(target_arch = "wasm32")))]
    pub(crate) async fn new_headless_routed(
        width: u32,
        height: u32,
        local_routing: crate::local_routing::LocalRouting,
    ) -> Self {
        Self::new_inner(None, (width, height), local_routing).await
    }

    async fn new_inner(
        window: Option<Arc<Window>>,
        headless_size: (u32, u32),
        local_routing: crate::local_routing::LocalRouting,
    ) -> Self {
        let size = match &window {
            Some(w) => w.inner_size(),
            None => winit::dpi::PhysicalSize::new(headless_size.0, headless_size.1),
        };
        // Clamp to 1 on both axes — on WASM, winit's initial inner_size() can be
        // 0x0 before the ResizeObserver fires, which would make aspect = 0.0
        // and produce an infinite view_proj[0][0]. The actual aspect is set
        // on the first resize event and in the post-init resync in resumed().
        let aspect = (size.width.max(1) as f32) / (size.height.max(1) as f32);

        #[cfg(target_arch = "wasm32")]
        Self::set_status("Creating world...");

        let registry = BlockRegistry::new();
        let mut world = World::new();
        // Spec 27 Phase 5 — engine-bundled curated plans for village
        // procgen. Empty registry = village_gen falls back to the
        // existing hardcoded shape (gameplay-neutral).
        world.load_bundled_plans();
        // Owner-inbox #18 — register built-in micro-model overrides (flowers etc.)
        // so registered blocks render their baked sub-voxel shell. Empty until a
        // block is bound (Phase C); the renderer uploads the per-type geometry via
        // `sync_micro_models` on first chunk load.
        world.load_bundled_micro_models(&registry);
        let biome_gen = crate::biome::BiomeGenerator::new(42, crate::biome::Generator::V2);

        #[cfg(target_arch = "wasm32")]
        Self::set_status("Generating textures...");

        // Activate the persisted texture-pack selection before the atlas is built,
        // so the saved pack is in effect on the first frame (P3c).
        #[cfg(not(target_arch = "wasm32"))]
        texture_registry::init_active_pack_from_disk();
        // The Look: the classic-tiles choice must be known before the first atlas.
        crate::look_art::set_classic(crate::graphics_settings::GraphicsSettings::load().classic_look);
        // Procedural set + any active disk texture pack's named overrides (P2).
        let textures = texture_registry::base_textures();

        #[cfg(target_arch = "wasm32")]
        Self::set_status("Initializing GPU renderer...");

        let renderer = match &window {
            Some(w) => Renderer::new(w.clone(), &textures).await,
            None => Renderer::new_headless(size.width, size.height, &textures).await,
        };

        #[cfg(target_arch = "wasm32")]
        Self::set_status("Starting game...");

        let mut input = InputState::new();
        let mut audio = crate::audio::AudioEngine::new();
        // Graphics settings for this device. A first run (nothing persisted yet,
        // real window only) starts on the preset the adapter and platform call
        // for, with auto quality on; an existing file is loaded as it stands.
        let graphics = {
            let first_run = if window.is_some()
                && crate::graphics_settings::GraphicsSettings::is_first_run()
            {
                let is_touch =
                    cfg!(target_os = "android") || crate::touch_input::is_touch_device();
                let class = renderer.adapter_device_type();
                let preset = crate::graphics_settings::recommend_preset(
                    class,
                    is_touch,
                    cfg!(target_arch = "wasm32"),
                );
                log::info!(
                    "First run: adapter {class:?}, touch {is_touch} -> {} preset, auto quality on",
                    preset.label()
                );
                Some(preset)
            } else {
                None
            };
            crate::graphics_settings::GraphicsSettings::load_or_first_run(first_run)
        };
        // Settings → Controls: the player's key bindings (Spec 05 §1.9).
        if let Some(ignored) = input.apply_overrides(&graphics.key_bindings) {
            crate::keybindings::log_ignored(&ignored);
        }
        // Persisted master volume + mute (per-device, native and web).
        {
            audio.configure(&graphics);
            // B2a — every JoinRequest announces this machine's render distance.
            crate::remote_client::set_join_render_distance(graphics.render_distance);
        }

        // Create a single PlayerSlot for player 0
        let spawn = glam::Vec3::new(0.5, 80.0, 0.5);
        let mut player0 = crate::player_slot::PlayerSlot::new(0, spawn, aspect);
        // Debug shortcut: pre-open the crafting UI so headless inspection has
        // something to render. Paired with `AXENSTAX_AUTO_INVENTORY=1` →
        // `GameMode::Playing` below. Used by the dev-side screenshot capture
        // path when no input-injection tool (xdotool) is available.
        if std::env::var("AXENSTAX_AUTO_INVENTORY").ok().as_deref() == Some("1") {
            player0.crafting_ui.open_player_crafting(&player0.inventory, &player0.armour_slots, &player0.offhand);
            log::info!("AXENSTAX_AUTO_INVENTORY=1 — booting into Playing with crafting UI open");
        }
        let screens = crate::screen::compute_screen_layout(1, renderer.width, renderer.height);

        Self {
            world_name: "default".to_string(),
            renderer,
            window: match window {
                Some(w) => crate::game_window::GameWindow::Real(w),
                None => crate::game_window::GameWindow::Headless {
                    width: size.width,
                    height: size.height,
                },
            },
            world,
            registry,
            // Capture the seed before moving biome_gen into the struct so we
            // can derive the Proof-of-Play secret below.
            // Placeholder until a world loads (`apply_world_seed` installs the
            // world's own secret); random, never seed-derived.
            pop_server_secret: crate::proof_of_play::gen_world_secret(),
            biome_gen,
            input,
            audio,
            last_tick: Instant::now(),
            tick_accumulator: Duration::ZERO,
            frame_pace_instant: Instant::now(),
            #[cfg(target_arch = "wasm32")]
            frame_cap: crate::graphics_settings::FrameCap::new(),
            #[cfg(target_arch = "wasm32")]
            raf_period: crate::quality_governor::RafPeriod::new(),
            show_debug: false,
            minimap: crate::minimap::MinimapView::default(),
            map_screen: crate::minimap::MapScreen::default(),
            spawn_overlay: false,
            skin_picker_open: false,
            pending_skin_undo: false,
            pending_skin_redo: false,
            pending_skin_pin: false,
            build_guide: None,
            narrator: crate::narration::Narrator::default(),
            loaded_columns: ahash::AHashSet::new(),
            mission_idx: 0,
            mission_registry: Vec::new(),
            active_trial: None,
            trial_outcome: None,
            trial_bests: crate::trials::TrialBests::load(),
            postcard: crate::postcard_flow::PostcardFlow::Idle,
            load_queue: std::collections::VecDeque::new(),
            dirty_mesh_chunks: ahash::AHashSet::new(),
            falling_tick_counter: 0,
            water: WaterSystem::new(),
            lava: crate::lava::LavaSystem::new(),
            fire: crate::fire::FireSystem::new(),
            particles: crate::particles::ParticleSystem::new(),
            rain: Default::default(),
            wheel_sound: Default::default(),
            creature_sounds: Default::default(),
            sound_captions: Default::default(),
            event_sounds: Default::default(),
            particle_instances: Vec::new(),
            last_particle_frame: Instant::now(),
            particle_ambient_accum: 0.0,
            weather_storm_until: 0,
            lightning_flash: 0.0,
            thunder_queue: Default::default(),
            entity_was_in_water: ahash::AHashMap::new(),
            leaf_decay: LeafDecaySystem::new(),
            ecs: hecs::World::new(),
            // Spawn into the morning. `compute_sun` mapping: 0=midnight,
            // 6000=sunrise (still dim), 12000=noon. 7500 sits ~3/4 of the
            // way from dawn to noon — sun fully risen, brightness ≈ 0.75,
            // a clear "morning" feel without being noon-bright.
            // `reset_for_world_change` mirrors this on every menu → Playing
            // transition so loaded + new worlds both come up at morning.
            world_time: 7500,
            // 20-minute real-world day: 24000 ticks / (1 step * 20 TPS) = 1200 s = 20 min.
            // The previous `step: 4` (5-min day) was the alpha-fast BRIDGE
            // documented in CLAUDE.md; rolled back per playtest feedback that
            // "time is moving too fast." Runtime override remains available
            // via `/time speed <n>` for testing.
            world_time_step: 1,
            reputation_day: crate::reputation_day::DayClock::new(),
            night_calendar: Default::default(),
            calendar_id: crate::sim_clock::fresh_calendar_id(),
            reputation_day_offer: None,
            tick_counter: 0,
            pop_epoch_id: 0,
            chat: chat_ui::ChatState::new(),
            challenge_board_open: false,
            controls_card_open: false,
            show_objective: false,
            steps_with_pad: false,
            satoshi_brief: None,
            rig_studio_open: false,
            rig_studio: rig_studio_ui::RigStudioState::default(),
            workshop_painter: workshop_painter::WorkshopPainterUi::new(),
            workshop_play: false,
            wardrobe_open: false,
            wardrobe_block: None,
            wardrobe_rename: None,
            wardrobe_dirty: false,
            wardrobe_save_counter: 0,
            wardrobe_load_slot: std::rc::Rc::new(std::cell::RefCell::new(None)),
            wardrobe_user_acted: false,
            wardrobe_remember: true,
            #[cfg(not(target_arch = "wasm32"))]
            director: crate::director::DirectorCamera::default(),
            #[cfg(not(target_arch = "wasm32"))]
            replay_recorder: None,
            #[cfg(not(target_arch = "wasm32"))]
            replay_player: None,
            cmd_registry: {
                let mut r = commands::CommandRegistry::new();
                commands::builtins::register_all(&mut r);
                r
            },
            autosave_counter: 0,
            weather_rain_until: 0,
            weather_clear_until: 0,
            weather_lock_applied: None,
            wind: crate::wind::WindSample::CALM,
            graphics,
            governor: crate::quality_governor::Governor::new(),
            display_refresh: (None, None),
            play_mode: crate::play_mode::PlayMode::Survival,
            is_creative: false,
            is_commands_enabled: true,
            explosives_enabled: true,
            fire_spread_enabled: true,
            difficulty: "normal".to_string(),
            gamepad: crate::gamepad::GamepadSystem::new(),
            // Debug shortcut: AXENSTAX_AUTO_INVENTORY=1 boots straight into
            // Playing mode so headless inspection can capture the crafting UI
            // without driving the menu. Used to debug interaction-only bugs
            // when no xdotool / input-injection tool is available.
            mode: if std::env::var("AXENSTAX_AUTO_INVENTORY").ok().as_deref() == Some("1") {
                GameMode::Playing
            } else {
                // Web: the branded HTML bundle-loader (`index.html` #loading — voxel
                // hero + rotating cards) already covers the launch brand moment while
                // the WASM downloads, so the in-engine cosmetic splash would be a
                // SECOND, plainer brand screen back-to-back — what reads as "both the
                // new and the old loading screen". Skip straight to the lobby on web.
                // Native has no HTML loader, so it keeps the splash as its launch beat.
                #[cfg(target_arch = "wasm32")]
                {
                    GameMode::Menu(Box::new(crate::menu::MenuState::new()))
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    GameMode::Splash(crate::splash_ui::SplashState::new())
                }
            },
            players: vec![player0],
            screens,
            p1_gamepad: None,
            relaunch_seats: None,
            toast: None,
            blimp_band_seen: None,
            hints_shown: std::collections::HashSet::new(),
            passed_on_told: std::collections::HashSet::new(),
            gardener_told: crate::gardener_lines::Told::default(),
            place_edges: crate::places_edge::Edges::default(),
            standing_show: crate::standing_show_game::Show::default(),
            local_swing: std::collections::HashMap::new(),
            local_off_swing: std::collections::HashMap::new(),
            eating: std::collections::HashMap::new(),
            local_off_use: std::collections::HashSet::new(),
            local_guard: std::collections::HashSet::new(),
            local_sight: std::collections::HashSet::new(),
            spyglass_look: std::collections::HashMap::new(),
            shield_press: std::collections::HashMap::new(),
            local_sneak: std::collections::HashMap::new(),
            net_send_seq: 0,
            own_prediction: crate::prediction::OwnPrediction::new(),
            net_local_intent: crate::player_intent::PlayerIntent::default(),
            hosted_server: None,
            local_routing,
            #[cfg(not(target_arch = "wasm32"))]
            lan_host: None,
            standing_deeds: crate::places::standing::DEFAULT_STANDING_DEEDS,
            #[cfg(not(target_arch = "wasm32"))]
            fray_join: None,
            #[cfg(not(target_arch = "wasm32"))]
            npub_join: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            pending_keep: None,
            #[cfg(not(target_arch = "wasm32"))]
            launch_links: crate::launch_links::LaunchLinks::new(),
            #[cfg(not(target_arch = "wasm32"))]
            entry_toast: crate::lan_host::EntryToast::default(),
            remote_client: None,
            gate_trigger: None,
            #[cfg(not(target_arch = "wasm32"))]
            transit: None,
            #[cfg(not(target_arch = "wasm32"))]
            crossing: None,
            #[cfg(not(target_arch = "wasm32"))]
            far_ride_ask: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            transit_line: None,
            #[cfg(not(target_arch = "wasm32"))]
            travel_press: None,
            #[cfg(not(target_arch = "wasm32"))]
            way_home_load: None,
            #[cfg(not(target_arch = "wasm32"))]
            arch_view: None,
            #[cfg(not(target_arch = "wasm32"))]
            lamp_reads: None,
            #[cfg(not(target_arch = "wasm32"))]
            online_host: None,
            #[cfg(not(target_arch = "wasm32"))]
            online_join: None,
            #[cfg(not(target_arch = "wasm32"))]
            handover: None,
            #[cfg(not(target_arch = "wasm32"))]
            local_personal: None,
            #[cfg(not(target_arch = "wasm32"))]
            gameplay_preparation: None,
            #[cfg(not(target_arch = "wasm32"))]
            gameplay_preparation_generation: 0,
            #[cfg(not(target_arch = "wasm32"))]
            joined_host: None,
            #[cfg(not(target_arch = "wasm32"))]
            joined_continuation: None,
            #[cfg(not(target_arch = "wasm32"))]
            host_paused: false,
            #[cfg(not(target_arch = "wasm32"))]
            handover_click: None,
            #[cfg(not(target_arch = "wasm32"))]
            handover_consent_shown: None,
            #[cfg(not(target_arch = "wasm32"))]
            handover_offer_closed: None,
            #[cfg(not(target_arch = "wasm32"))]
            exit_now: false,
            #[cfg(test)]
            exit_calls: 0,
            #[cfg(test)]
            trials_started: Vec::new(),
            #[cfg(test)]
            test_menu_action: None,
            #[cfg(all(test, not(target_arch = "wasm32")))]
            test_prep: None,
            #[cfg(all(test, not(target_arch = "wasm32")))]
            test_relay: None,
            #[cfg(all(test, not(target_arch = "wasm32")))]
            test_join_keys: None,
            #[cfg(all(test, not(target_arch = "wasm32")))]
            test_fray_loopback: false,
            #[cfg(all(test, not(target_arch = "wasm32")))]
            test_copied: Vec::new(),
            #[cfg(test)]
            test_hud_click: None,
            #[cfg(all(test, not(target_arch = "wasm32")))]
            handover_fixture: None,
            #[cfg(not(target_arch = "wasm32"))]
            online_prep: None,
            #[cfg(not(target_arch = "wasm32"))]
            upnp_lease: None,
            #[cfg(not(target_arch = "wasm32"))]
            show_online_panel: false,
            #[cfg(not(target_arch = "wasm32"))]
            pending_online_world: None,
            #[cfg(not(target_arch = "wasm32"))]
            contacts_dirty: false,
            #[cfg(not(target_arch = "wasm32"))]
            persona_watch: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            household_watch: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            guardian_copy: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            seen_sign_in: crate::signet::native_signer::generation(),
            #[cfg(not(target_arch = "wasm32"))]
            chat_seats: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            known_names: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            pending_clipboard: None,
            #[cfg(not(target_arch = "wasm32"))]
            operator_snapshot: None,
            #[cfg(not(target_arch = "wasm32"))]
            pending_skin_dialog: None,
            #[cfg(not(target_arch = "wasm32"))]
            pending_skin_save_dialog: None,
            #[cfg(not(target_arch = "wasm32"))]
            plan_files: Default::default(),
            works_windows: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            plans_from_outside: crate::plans_from_outside::PlansFromOutside::HOME,
            #[cfg(not(target_arch = "wasm32"))]
            refused_marks: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            refuse_draft: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            pending_ghost_dialog: None,
            #[cfg(not(target_arch = "wasm32"))]
            pending_mc_import: None,
            peer_sounds: Default::default(),
            remote_players: Vec::new(),
            peer_ropes: Default::default(),
            host_rope_log: Default::default(),
            bloom: crate::bloom::BloomField::new(),
            tally: crate::tally::Tally::default(),
            tally_stock: crate::tally::StockMeter::default(),
            feast_toast: None,
            bloom_present: crate::bloom::present::BloomPresent::default(),
            remote_swing: std::collections::HashMap::new(),
            remote_items: crate::remote_entities::RemoteItems::default(),
            remote_projectiles: crate::remote_entities::RemoteProjectiles::default(),
            remote_mobs: crate::remote_mobs::RemoteMobs::default(),
            remote_mobs_clock: None,
            own_health: crate::health_sync::OwnHealth::new(),
            joiner_actions: crate::joiner_actions::JoinerActions::default(),
            #[cfg(not(target_arch = "wasm32"))]
            plan_takes: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            plan_builds_client: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            joined_build: Default::default(),
            sent_uses: Default::default(),
            pending_block_changes: Default::default(),
            window_inbox: Default::default(),
            pending_mined: Vec::new(),
            touch: crate::touch_input::TouchInput::new(),
            play_timing: Default::default(),
            last_menu_frame: None,
            reserve: crate::reserve::ReserveState::synthetic_default(),
            fund_dialog: None,
            sats_policy: crate::economy::ServerSatsPolicy::default(),
            pending_spawn_pref: crate::spawn_pref::SpawnPref::Default,
            pending_join_spawn: None,
            chunk_intake: crate::chunk_intake::ChunkIntake::default(),
            join_ring_wait: None,
            joined_push_only: false,
            world_preloaded: false,
            pending_workshop_reset: false,
            pending_scenario_launch: None,
            scenario_fresh_arena: false,
            arena_spawn: None,
            island: None,
            island_return: None,
            island_arrival: None,
            trial_end: crate::trials_loop::EndCard::default(),
            live_world: None,
            session_saves: crate::world_exit::SessionSaves::default(),
            #[cfg(not(target_arch = "wasm32"))]
            background_save: None,
            #[cfg(not(target_arch = "wasm32"))]
            world_session: Default::default(),
            #[cfg(target_arch = "wasm32")]
            web_save: Default::default(),
            #[cfg(target_arch = "wasm32")]
            web_revision: wasm_bindgen::JsValue::NULL,
            pending_menu_action: None,
            region_broadcast_queue: Default::default(),
            pending_skin_adopt: None,
            local_cosmetic: crate::cosmetics::CosmeticDescriptor::default(),
            skin_wardrobe: crate::skin_wardrobe::SkinWardrobe::new(),
            wardrobe_loaded: false,
            skin_panel: crate::menu::SkinPanelState::default(),
            skin_paint: None,
            pending_skin_paint: None,
            pending_workshop_for_skin: false,
            workshop_paint_stroke_active: false,
            export_help_open: false,
            export_help_unsaved: false,
            export_help_arm: crate::skin_uv::ArmModel::Classic,
            settings_panel: crate::menu::SettingsPanelState::default(),
            #[cfg(not(target_arch = "wasm32"))]
            lobby_relays_ui: crate::relays_ui::RelaysUiState::default(),
            #[cfg(target_arch = "wasm32")]
            skin_pick_slot: std::rc::Rc::new(std::cell::RefCell::new(None)),
            #[cfg(target_arch = "wasm32")]
            ghost_pick_slot: std::rc::Rc::new(std::cell::RefCell::new(None)),
            #[cfg(target_arch = "wasm32")]
            skin_pick_token: 0,
            #[cfg(target_arch = "wasm32")]
            skin_wb_load_slot: std::rc::Rc::new(std::cell::RefCell::new(None)),
            #[cfg(target_arch = "wasm32")]
            skin_mc_import_slot: std::rc::Rc::new(std::cell::RefCell::new(None)),
            mc_import_token: std::rc::Rc::new(std::cell::Cell::new(0)),
            exhibit_art_slot: std::rc::Rc::new(std::cell::RefCell::new(Vec::new())),
            exhibit_art_requested: false,
            #[cfg(target_arch = "wasm32")]
            pending_exhibit_images: Vec::new(),
            exhibit_tex_aspect: std::collections::HashMap::new(),
            #[cfg(target_arch = "wasm32")]
            beacon_browse_slot: std::rc::Rc::new(std::cell::RefCell::new(None)),
            #[cfg(target_arch = "wasm32")]
            beacon_following_slot: std::rc::Rc::new(std::cell::RefCell::new(None)),
            #[cfg(target_arch = "wasm32")]
            beacon_adopt_slot: std::rc::Rc::new(std::cell::RefCell::new(None)),
            skin_user_acted: false,
            #[cfg(not(target_arch = "wasm32"))]
            skin_tints_seeded: false,
            scenario: None,
            showcase: crate::showcase::ShowcaseConfig::default(),
            basket: crate::showcase::Basket::new(),
            showcase_exited: false,
            collect_requested: false,
        }
    }

    fn capture_cursor(&mut self) {
        let window = &self.window;
        let _ = window
            .set_cursor_grab(CursorGrabMode::Confined)
            .or_else(|_| window.set_cursor_grab(CursorGrabMode::Locked));
        window.set_cursor_visible(false);
        self.input.cursor_captured = true;
    }

    /// A key goes down. Tier 3 S8g (S8g-1 rechecks 3 and 4): a grapple press made while
    /// the seat is out of play (paused, a screen open, dead: `touch_suspended`, the same gate the
    /// touch buttons use) is refused here, where it is made, so no resume can let it through.
    /// Taking the cursor back clears nothing, so the native focus reconciliation never drops a
    /// press made in play.
    pub(crate) fn press_key(&mut self, key: KeyCode) {
        self.input.key_pressed(key);
        if self.touch_suspended() {
            self.input.grapple = false;
            self.input.help_panel = false;
        }
    }

    fn release_cursor(&mut self) {
        let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        self.window.set_cursor_visible(true);
        self.input.cursor_captured = false;
        // Tier 3 S8g (S8g-1 recheck N3) — freeing the cursor (a screen, the pause, a lost
        // focus) drops the keyboard seat's pending grapple press at once, so a screen opened
        // and shut again between two frames never lets it through.
        if let Some(p) = self.players.first_mut() {
            p.grapple_edge = None;
        }
        // And a press not yet latched (S8g-1 recheck 2): G or the touch button pressed
        // since the last frame, before a pause and resume that both come before the next frame.
        self.input.grapple = false;
        self.touch.grapple_pressed = false;
    }

    /// Discard the gesture even if the window was already free. The
    /// dialog's eventual text answer belongs to its broker.
    fn release_unfocused_inputs(&mut self) {
        self.play_timing.reset();
        self.gamepad.release_unfocused();
        interrupt_input(&mut self.input, &mut self.touch);
        if self.input.cursor_captured {
            self.release_cursor();
        } else if let Some(player) = self.players.first_mut() {
            player.grapple_edge = None;
        }
    }

    /// Pause play: free the cursor, show the pause buttons (never a stale "Your look" panel)
    /// and drop every seat's pending grapple press (Tier 3 S8g, S8g-1 recheck N3: an Esc
    /// pause and an Esc resume both before the next frame let a press through). The one way in
    /// for Esc, Start, a lost controller and a frozen crafting window.
    pub(crate) fn pause_game(&mut self) {
        self.silence_ambience();
        self.gamepad.consume_all_menu_actions();
        self.play_timing.route.interrupt();
        self.play_timing.route.open = false;
        self.release_cursor();
        self.touch.set_suspended(true);
        self.skin_panel.open = false;
        self.mode = GameMode::Paused { confirm_quit: false, confirm_creative: false };
        for p in &mut self.players {
            p.grapple_edge = None;
        }
    }

    // Call sites (e.g. the resize handler) currently inline
    // `self.window.inner_size().width.max(1)` themselves rather than calling
    // these — a reuse opportunity, not touched here (out of scope for a
    // clippy pass).
    #[allow(dead_code)]
    fn width(&self) -> u32 {
        self.window.inner_size().width.max(1)
    }

    #[allow(dead_code)]
    fn height(&self) -> u32 {
        self.window.inner_size().height.max(1)
    }

    /// Surface a toast when a tool either just broke or just dropped below
    /// 10 % durability. No-op when the tool didn't cross the threshold this
    /// use. Called from every site that invokes `use_hotbar_tool` so the
    /// kid is never surprised by a snapped pickaxe.
    pub(crate) fn handle_tool_use(&mut self, pidx: usize, result: Option<crate::inventory::ToolUseInfo>) {
        const LOW_THRESHOLD: f32 = 0.10;
        let Some(info) = result else { return; };
        let (cue, message) = if info.just_broke {
            (crate::game_sounds::actions::TOOL_BROKE, format!("Your {} broke!", info.display_name))
        } else if info.before_pct > LOW_THRESHOLD && info.after_pct <= LOW_THRESHOLD {
            (crate::game_sounds::actions::TOOL_WORN, format!("Your {} is almost broken — repair or replace soon.", info.display_name))
        } else {
            return;
        };
        self.seat_cue(pidx, cue);
        let warning = Some((message, Instant::now() + Duration::from_secs(3)));
        if self.players.len() == 1 {
            self.toast = warning;
        } else {
            self.players[pidx].tool_warning = warning;
        }
    }
}

/// Home, screen lock or a dialog can take away the input queue before
/// key-up or finger-up. Drop holds and pending actions together.
fn interrupt_input(input: &mut InputState, touch: &mut crate::touch_input::TouchInput) {
    input.release_all_inputs();
    input.end_frame();
    touch.release_all();
}

/// A native window can return without another resumed callback. Its first
/// redraw rebuilds the surface, even if the previous window was revoked.
#[cfg(any(target_os = "android", test))]
fn android_can_redraw(surface_live: bool, window: &crate::game_window::GameWindow) -> bool {
    surface_live || {
        let size = window.inner_size();
        size.width > 0 && size.height > 0
    }
}

#[cfg(test)]
mod interrupted_input_tests {
    use super::*;

    #[test]
    fn losing_the_input_queue_releases_the_stick_and_pending_actions() {
        let mut keys = InputState::new();
        keys.key_pressed(KeyCode::KeyW);
        keys.key_pressed(KeyCode::KeyE);
        keys.mouse_moved(9.0, 12.0);
        let mut touch = crate::touch_input::TouchInput::new();
        touch.set_display(1280.0, 720.0, 1.0);
        touch.on_touch_start(7, 120.0, 520.0);
        touch.on_touch_move(7, 120.0, 390.0);
        touch.place_pressed = true;
        touch.grapple_pressed = true;
        touch.chat_pressed = true;
        assert!(keys.forward() && keys.to_intent().toggle_inventory);
        assert!(touch.to_intent().move_forward > 0.5);

        // A focus loss may be followed by suspension with no frame in between.
        interrupt_input(&mut keys, &mut touch);
        interrupt_input(&mut keys, &mut touch);
        touch.on_touch_move(7, 120.0, 300.0);
        assert!(!keys.forward() && !keys.to_intent().toggle_inventory);
        assert_eq!((keys.mouse_dx, keys.mouse_dy), (0.0, 0.0));
        let intent = touch.take_tick_intent();
        assert_eq!(intent.move_forward, 0.0);
        assert!(!intent.place_block && !intent.grapple && !touch.take_chat_pressed());
        touch.on_touch_start(7, 120.0, 520.0);
        touch.on_touch_move(7, 120.0, 390.0);
        assert!(touch.to_intent().move_forward > 0.5, "a new gesture can reuse the same ID");
    }

    #[test]
    fn android_idles_without_a_window_and_rebuilds_on_its_return() {
        use crate::game_window::GameWindow;
        let background = GameWindow::Headless { width: 0, height: 0 };
        let tablet = GameWindow::Headless { width: 1536, height: 1152 };
        assert!(!android_can_redraw(false, &background));
        assert!(android_can_redraw(false, &tablet));
        assert!(android_can_redraw(true, &tablet));
    }
}

struct App {
    state: Option<GameState>,
    /// D3 — handed to the `GameState` this app builds.
    local_routing: crate::local_routing::LocalRouting,
    /// Tier 3 S2 (T §7.2) — the host's `standing_deeds` the launch asked for (`--standing-deeds`,
    /// else `AXENSTAX_STANDING_DEEDS`; [`launch_standing_deeds`]), the starting value of the
    /// `GameState` this app builds. The hosting panel overrides it for the session.
    standing_deeds: u8,
    #[cfg(target_arch = "wasm32")]
    pending_state: std::rc::Rc<std::cell::RefCell<Option<GameState>>>,
    /// Display: the windowed size and place waiting to be remembered (debounced).
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    geom: window_plan::GeomSaver,
}

impl App {
    fn new(local_routing: crate::local_routing::LocalRouting, standing_deeds: u8) -> Self {
        Self {
            state: None,
            local_routing,
            standing_deeds,
            #[cfg(target_arch = "wasm32")]
            pending_state: std::rc::Rc::new(std::cell::RefCell::new(None)),
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            geom: window_plan::GeomSaver::default(),
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }

        let window_attrs = Window::default_attributes()
            .with_title("Axe'n'Stax")
            .with_inner_size(PhysicalSize::new(1280, 720));

        // Copperline window/taskbar icon (native desktop only — no web, no APK).
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        let window_attrs = window_attrs.with_window_icon(brand::window_icon());

        // Wayland app id / X11 WM_CLASS = the packaged identifier
        // (tools/packaging/packager.toml), so the compositor matches the
        // installed `.desktop` entry and its icon. winit's X11 and Wayland
        // `with_name` write the same field, so one trait import covers both.
        #[cfg(target_os = "linux")]
        let window_attrs = {
            use winit::platform::wayland::WindowAttributesExtWayland;
            window_attrs.with_name("com.axenstax.engine", "axenstax-engine")
        };

        // Native launches in BORDERLESS FULLSCREEN on the current monitor (no
        // resolution switch — multi-monitor safe). The 1280×720 above is the
        // windowed fallback size when the player toggles out with F11. WASM keeps
        // its canvas sizing path (browser owns fullscreen).
        //
        // Android is excluded: there are no monitors to enumerate and no window
        // decorations to remove — the Activity already owns the whole screen and
        // the requested inner size is ignored. Borderless(None) there is at best
        // a no-op and at worst a panic in the monitor lookup.
        //
        // Display setting: the saved mode (Fullscreen by default, so an old settings
        // file launches as before) and the last windowed size and place decide the
        // window; `window_plan::window_attributes_for` makes the choice.
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        let window_attrs = {
            #[cfg(target_os = "linux")]
            let can_position = {
                use winit::platform::wayland::ActiveEventLoopExtWayland;
                // Wayland does not let a client place its window: skip the position.
                !event_loop.is_wayland()
            };
            #[cfg(not(target_os = "linux"))]
            let can_position = true;
            let monitors: Vec<window_plan::MonitorRect> = event_loop
                .available_monitors()
                .map(|m| {
                    let (p, s) = (m.position(), m.size());
                    window_plan::MonitorRect { x: p.x, y: p.y, w: s.width, h: s.height }
                })
                .collect();
            let plan = window_plan::window_attributes_for(
                &crate::graphics_settings::GraphicsSettings::load(),
                &monitors,
                can_position,
            );
            let mut attrs = window_attrs
                .with_inner_size(PhysicalSize::new(plan.size.0, plan.size.1))
                .with_decorations(plan.decorations);
            if let Some((x, y)) = plan.position {
                attrs = attrs.with_position(winit::dpi::PhysicalPosition::new(x, y));
            }
            if plan.fullscreen {
                attrs = attrs.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
            }
            attrs
        };

        let window = Arc::new(event_loop.create_window(window_attrs).unwrap());

        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut state = pollster::block_on(GameState::new(window, self.local_routing));
            state.standing_deeds = self.standing_deeds;
            self.state = Some(state);
        }

        #[cfg(target_arch = "wasm32")]
        {
            // Insert the winit canvas into the DOM
            use winit::platform::web::WindowExtWebSys;
            let canvas = window.canvas().expect("winit should create a canvas on WASM");
            canvas.style().set_css_text("width: 100%; height: 100%;");
            web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.body())
                .expect("document body")
                .append_child(&canvas)
                .expect("append canvas");

            // Size the canvas backing store to the browser viewport. CSS width:100% alone
            // leaves the canvas's width/height DOM attributes at 1x1 (winit's default),
            // so wgpu renders into a 1-pixel surface that's stretched invisibly by CSS.
            //
            // The backing store MUST be in *physical* pixels (CSS px × devicePixelRatio).
            // winit reports inner_size()/scale_factor() in physical px, the wgpu surface is
            // configured from inner_size(), and egui's pixels_per_point is the DPR — so a
            // logical-px backing store (DPR ignored) leaves the surface/viewport at 1/DPR
            // scale and the scene renders into the top-left corner. On desktop (DPR=1)
            // logical==physical so it's invisible; on mobile (DPR=2+) it's a fraction of
            // the screen (quarter at DPR=2). Always multiply CSS px by the DPR.
            let web_window = web_sys::window().expect("web window");
            let dpr = web_window.device_pixel_ratio().max(1.0);
            let vw = web_window.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1280.0);
            let vh = web_window.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(720.0);
            let pw = ((vw * dpr).round() as u32).max(1);
            let ph = ((vh * dpr).round() as u32).max(1);
            canvas.set_width(pw);
            canvas.set_height(ph);
            let _ = window.request_inner_size(PhysicalSize::new(pw, ph));
            log::info!("WASM: initial canvas sized to {}x{} physical (dpr {})", pw, ph, dpr);

            // Re-size the canvas on browser resize so the surface tracks the viewport.
            {
                use wasm_bindgen::JsCast;
                let window_for_resize = window.clone();
                let canvas_for_resize = canvas.clone();
                let closure = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
                    let w = web_sys::window().expect("web window");
                    // Physical px = CSS px × devicePixelRatio (see initial-sizing note above).
                    let dpr = w.device_pixel_ratio().max(1.0);
                    let vw = w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1280.0);
                    let vh = w.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(720.0);
                    let pw = ((vw * dpr).round() as u32).max(1);
                    let ph = ((vh * dpr).round() as u32).max(1);
                    canvas_for_resize.set_width(pw);
                    canvas_for_resize.set_height(ph);
                    let _ = window_for_resize.request_inner_size(PhysicalSize::new(pw, ph));
                    window_for_resize.request_redraw();
                });
                let _ = web_window.add_event_listener_with_callback(
                    "resize",
                    closure.as_ref().unchecked_ref(),
                );
                closure.forget();
            }

            // Don't hide loading screen yet — keep it visible until the game renders.
            // It will be hidden when GameState init completes.

            // On WASM, we can't block on async. Spawn the init and store the
            // result in a shared cell that we check each frame.
            let pending = self.pending_state.clone();
            let window_clone = window.clone();
            let local_routing = self.local_routing;
            let standing_deeds = self.standing_deeds;
            wasm_bindgen_futures::spawn_local(async move {
                log::info!("WASM: starting GameState init...");
                let mut state = GameState::new(window, local_routing).await;
                state.standing_deeds = standing_deeds;
                log::info!("WASM: GameState init complete!");
                *pending.borrow_mut() = Some(state);
                // Trigger a redraw so the event loop picks up the new state
                window_clone.request_redraw();
            });
        }
    }

    /// The game is closing, by whichever path asked the loop to exit: this game's `Once` grants
    /// end with it (Tier 3 S10a D-G4a-1; they were never written).
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        #[cfg(not(target_arch = "wasm32"))]
        crate::admin::end_once_grants();
        // Display: write a window size / place that was still waiting out its delay.
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        if let (Some(state), Some(taken)) = (&mut self.state, self.geom.take_now())
            && window_plan::record_geometry(&mut state.graphics, taken)
        {
            state.graphics.save();
        }
    }

    /// Android destroys the native window (and therefore the wgpu surface)
    /// every time the app is backgrounded. Desktop and web never do this, which
    /// is why `resumed`'s `if self.state.is_some() { return }` guard is safe.
    ///
    /// Drop the surface here so nothing draws into a dead handle. It is rebuilt
    /// lazily by `Renderer::ensure_surface` on the next render, NOT on
    /// `resumed` — winit's Android backend was observed not to re-emit
    /// `resumed` after a background/foreground cycle (Pixel 8, 2026-07).
    #[cfg(target_os = "android")]
    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        log::info!("Android: suspended — dropping the wgpu surface");
        if let Some(state) = self.state.as_mut() {
            state.release_unfocused_inputs();
            state.audio.suspend_pack(true);
            state.silence_ambience();
            state.renderer.surface = None;
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        // On WASM, check if async init has completed
        #[cfg(target_arch = "wasm32")]
        if self.state.is_none() {
            let ready = self.pending_state.borrow().is_some();
            if ready {
                self.state = self.pending_state.borrow_mut().take();
                log::info!("GameState ready (WASM async init complete)");
                // Hide loading screen now that the game is ready
                if let Some(loading) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id("loading"))
                {
                    let _ = loading.set_attribute("style", "display:none");
                }
                // winit's ResizeObserver fires its initial Resized event during
                // async init, before self.state exists — so the early-return in
                // this handler drops it and the wgpu surface stays at its 1x1
                // default. Force a one-time resize to the current viewport here.
                if let Some(state) = self.state.as_mut() {
                    use winit::platform::web::WindowExtWebSys;
                    let web_window = web_sys::window().expect("web window");
                    // Physical px = CSS px × devicePixelRatio (see initial-sizing note above).
                    let dpr = web_window.device_pixel_ratio().max(1.0);
                    let vw = web_window.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1280.0);
                    let vh = web_window.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(720.0);
                    let w = ((vw * dpr).round() as u32).max(1);
                    let h = ((vh * dpr).round() as u32).max(1);
                    if let Some(canvas) = state.window.canvas() {
                        canvas.set_width(w);
                        canvas.set_height(h);
                    }
                    state.renderer.resize(w, h);
                    state.screens = crate::screen::compute_screen_layout(
                        state.players.len(),
                        w,
                        h,
                    );
                    // Sync camera aspect alongside renderer — the initial
                    // PlayerSlot::new aspect was computed from winit's 0x0
                    // inner_size, so view_proj would otherwise keep an
                    // infinite [0][0] until the first window resize fires.
                    for screen in &state.screens {
                        let pidx = match &screen.content {
                            crate::screen::ScreenContent::LocalPlayer(idx) => *idx,
                        };
                        if let Some(p) = state.players.get_mut(pidx) {
                            p.camera.aspect = screen.viewport.aspect();
                        }
                    }
                    log::info!("WASM: post-init resync renderer to {}x{}", w, h);
                }
            }
        }

        let Some(state) = &mut self.state else {
            return;
        };

        // egui derives key repeats itself, after winit's repeat flag is lost.
        // Holding Back must leave exactly one layer, including inside egui.
        #[cfg(target_os = "android")]
        if matches!(&event, WindowEvent::KeyboardInput {
            event: KeyEvent {
                logical_key: Key::Named(NamedKey::BrowserBack),
                state: ElementState::Pressed,
                repeat: true,
                ..
            },
            ..
        }) {
            return;
        }

        // Don't let a key press resume play or edit the world underneath
        // Save and Quit. Releases still clear previously held inputs.
        #[cfg(target_arch = "wasm32")]
        if state.web_save.busy()
            && matches!(event,
                WindowEvent::KeyboardInput { event: KeyEvent { state: ElementState::Pressed, .. }, .. }
                | WindowEvent::MouseInput { state: ElementState::Pressed, .. }
                | WindowEvent::MouseWheel { .. })
        {
            return;
        }

        // Settings → Controls is waiting for a key (Spec 05 §1.9): the next
        // key or mouse press is the new binding and nothing else sees it, not
        // egui (Enter must not re-press the focused Change button; Esc cancels
        // the capture instead of closing Settings) and not the game. A key
        // repeat is eaten without acting. Touch is never captured.
        let press = match &event {
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key, logical_key, state: ElementState::Pressed, repeat, .. },
                ..
            } => Some(if *repeat {
                None
            } else {
                physical_key_code(*physical_key, logical_key).map(crate::keybindings_ui::CapturePress::Key)
            }),
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => {
                Some(Some(crate::keybindings_ui::CapturePress::Mouse(*button)))
            }
            _ => None,
        };
        if let Some(press) = press
            && state.settings_panel.controls.capture_active(state.renderer.egui.ctx.cumulative_pass_nr())
        {
            if let Some(press) = press
                && state.settings_panel.controls.take_press(&mut state.graphics, press).changed
            {
                state.graphics.save();
                state.sync_key_bindings();
            }
            return;
        }

        // Pass events to egui first. (Window events only arrive with a real
        // window, so the headless arm of the gate is unreachable in practice.)
        // While the cursor is captured for 3D play, pointer events are withheld
        // from egui: no clickable UI is up then, and an overlay left
        // interactable by mistake would otherwise re-show the cursor every
        // frame (egui's `set_cursor_visible(true)`). Gameplay reads the mouse
        // through its own input path, so nothing is lost. Ported from the
        // 2026-06-26 native-polish branch as a systemic guard behind the
        // per-panel `interactable(false)` fixes.
        let suppress_egui_pointer = state.input.cursor_captured
            && matches!(
                event,
                WindowEvent::CursorMoved { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::CursorEntered { .. }
                    | WindowEvent::CursorLeft { .. }
            );
        let egui_consumed = !suppress_egui_pointer
            && state
                .window
                .winit_arc()
                .is_some_and(|w| state.renderer.egui.on_window_event(w, &event));

        match event {
            WindowEvent::CloseRequested => {
                // Native only — the browser has no close-save (its autosave
                // rides IndexedDB). `GameState::close_window` saves a live own
                // world or arena like Save & Quit; a close-save that fails
                // keeps the window open (to retry), and the next close tries
                // once more and quits either way, keeping the autosave.
                #[cfg(not(target_arch = "wasm32"))]
                {
                    // CP12 (CP10 review MEDIUM-1): the one exit function.
                    // It retires online hosting first (even when the close
                    // stays), then closes, then gives a handover publication
                    // in flight its bounded grace.
                    if state.exit_app() {
                        event_loop.exit();
                    } else {
                        state.window.request_redraw();
                    }
                }
                #[cfg(target_arch = "wasm32")]
                event_loop.exit();
            }

            // Display: remember where a windowed (not fullscreen, not maximised)
            // window was put. Wayland sends no move events; the size still works.
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            WindowEvent::Moved(pos) => {
                if state.window.fullscreen().is_none() && !state.window.is_maximized() {
                    self.geom.note_pos((pos.x, pos.y), std::time::Instant::now());
                }
            }

            WindowEvent::Resized(size) => {
                #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
                if state.window.fullscreen().is_none() && !state.window.is_maximized() {
                    self.geom.note_size((size.width, size.height), std::time::Instant::now());
                }
                #[cfg(target_arch = "wasm32")]
                {
                    use winit::platform::web::WindowExtWebSys;
                    if let Some(canvas) = state.window.canvas() {
                        // winit's ResizeObserver may reset canvas backing to 1x1 if
                        // CSS layout hadn't settled when the observer first ticked.
                        // Force the backing store to match the Resized event dims so
                        // the wgpu surface always renders at the right resolution.
                        canvas.set_width(size.width.max(1));
                        canvas.set_height(size.height.max(1));
                    }
                    log::info!("WASM: Resized to {}x{}", size.width, size.height);
                }
                state.renderer.resize(size.width, size.height);
                state.screens = crate::screen::compute_screen_layout(
                    state.players.len(),
                    size.width,
                    size.height,
                );
                for screen in &state.screens {
                    let pidx = match &screen.content {
                        crate::screen::ScreenContent::LocalPlayer(idx) => *idx,
                    };
                    if let Some(p) = state.players.get_mut(pidx) {
                        p.camera.aspect = screen.viewport.aspect();
                    }
                }
                // Size and scale for the touch hotbar hit-band, taken from the
                // window (see `sync_touch_metrics`: egui's own ppp is still 1.0
                // here on a phone, before its first frame).
                state.sync_touch_metrics();
            }

            // A scale change (moving between monitors, the browser zoom, an
            // Android display-size change) moves the drawn hotbar: keep the
            // touch hit-band on it.
            WindowEvent::ScaleFactorChanged { .. } => {
                state.sync_touch_metrics();
            }

            WindowEvent::CursorMoved { position, .. } => {
                // Crafting UI mouse tracking (for cursor item follow)
                if state.players[0].crafting_ui.open {
                    let w = state.window.inner_size().width.max(1) as f32;
                    let h = state.window.inner_size().height.max(1) as f32;
                    let ndc_x = (position.x as f32 / w) * 2.0 - 1.0;
                    let ndc_y = 1.0 - (position.y as f32 / h) * 2.0;
                    state.players[0].crafting_ui.mouse_ndc = [ndc_x, ndc_y];
                }
            }

            WindowEvent::Focused(focused) => {
                if !focused {
                    state.audio.suspend_pack(true);
                    state.silence_ambience();
                    // Focus lost (alt-tab / switching windows or tabs). The OS/browser
                    // silently drops the pointer grab and stops sending key-up events, so:
                    //   • held movement keys would stay latched (stuck WASD on return)
                    //   • cursor_captured would stay stale-true → the next click hits the
                    //     break/place path instead of re-capturing, and on web no
                    //     MouseMotion deltas arrive without pointer lock, so the view
                    //     won't turn ("trackpad is off").
                    state.release_unfocused_inputs();
                } else {
                    // A background tab can spend minutes without a frame.
                    state.play_timing.reset();
                    // Returning: discard any stray accumulated look-delta so the camera
                    // doesn't snap. Re-capture happens on the next click — that's the only
                    // way to re-acquire pointer lock on web anyway.
                    state.input.mouse_dx = 0.0;
                    state.input.mouse_dy = 0.0;
                }
            }

            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key,
                        ref logical_key,
                        state: key_state,
                        repeat,
                        ..
                    },
                ..
            } => {
                // Android's Back button carries NO physical key code — winit
                // maps it to PhysicalKey::Unidentified and reports it only as
                // the logical NamedKey::BrowserBack. Fold it onto Escape, whose
                // arm below already implements the layered close Back should
                // have: dialog → explorer → recipe book → inventory → villager →
                // build choice → any open panel → pause, and quit only from the
                // lobby root. Without this, Back tore the app down mid-world.
                //
                // The other half is in tools/packaging/android/AndroidManifest.xml:
                // on Android 16+ with targetSdk 36, predictive back is on by
                // default and KEYCODE_BACK is never dispatched (the system just
                // finishes the Activity); `enableOnBackInvokedCallback="false"`
                // opts back into the key-event path handled here.
                //
                // Desktop/web: an unidentified key fell through this arm before
                // and returns here now — nothing follows the match, so same thing.
                let Some(key) = physical_key_code(physical_key, logical_key) else {
                    // Any other unidentified key is not ours to interpret.
                    return;
                };
                // Suppress all engine key handling while a DOM overlay (the
                // voice-feedback modal) has focus. feedback.js handles F6,
                // Space, and Escape itself while open.
                if crate::input::dom_overlay_blocks_input() {
                    return;
                }
                // The modal Controls card owns Page Up and Page Down for
                // scrolling. Preserve releases for held, rebound actions.
                if state.controls_card_open && key_state == ElementState::Pressed
                    && matches!(key, KeyCode::PageUp | KeyCode::PageDown)
                {
                    return;
                }
                // Chat overlay swallows keyboard while open. egui (via
                // on_window_event above) already handled the keystroke for
                // the text field, history, Enter, and Esc — we just need to
                // not double-process it as gameplay input.
                //
                // CRITICAL: still let key releases through. If the user was
                // holding W (or any movement key) when they pressed T to
                // open chat, dropping releases here would leave keys_held
                // stuck — the player walks forward after chat closes
                // without W being held. Releases never trigger gameplay
                // actions on their own; they only un-set held state.
                //
                // If an egui widget already consumed this key, it has
                // keyboard focus — the inventory-explorer search box being
                // the prime case. Don't ALSO run it as gameplay input, or
                // typing 'e'/'t'/'b' into the search box toggles the
                // inventory, opens chat, and closes the menu (the
                // 2026-05-30 playtest keyboard-trap bug). Same stuck-key
                // caveat as the chat guard above: always let releases
                // through so a movement key held when a widget grabbed
                // focus doesn't latch on. (`keybindings::route_key`.)
                // The whole routing decision (chat, a consumed key, a workstation window the
                // Inventory key closes) is `GameState::key_route`, which a test calls too.
                if state.key_route(key, matches!(key_state, ElementState::Pressed), egui_consumed)
                    == crate::keybindings::KeyRoute::ReleaseOnly
                {
                    if matches!(key_state, ElementState::Released) {
                        state.input.key_released(key);
                    }
                    return;
                }
                // Chat (T) or Command (/) opens the chat overlay during play,
                // as bound (`keybindings::chat_prefix`). Command pre-fills the
                // slash so the user can keep typing the command.
                // Gated by `is_commands_enabled` — set per-world via the menu's
                // Create dialog. Worlds created with Commands: OFF can't open
                // chat at all (no /give, no /time, no /tp).
                // No window of player 0's lets them through (a book, a sign, the inventory, ...):
                // `keybindings::chat_opens`.
                if matches!(key_state, ElementState::Pressed)
                    && !repeat
                    && let Some(prefix) = crate::keybindings::chat_opens(
                        state.input.bindings(),
                        crate::keybindings::Binding::Key(key),
                        matches!(state.mode, GameMode::Playing),
                        state.is_commands_enabled,
                        state.p0_ui_modal_open(),
                    )
                {
                    // Tier 3 S8g (S8g-1 recheck N3) — chat takes the keyboard seat's
                    // input without freeing the cursor: its pending grapple press goes now.
                    if let Some(p) = state.players.first_mut() {
                        p.grapple_edge = None;
                    }
                    state.chat.open_with_prefix(prefix);
                    return;
                }
                match key_state {
                ElementState::Pressed if !repeat => {
                    match key {
                        KeyCode::Escape => {
                            // Determine action first, then apply (avoids borrow conflict)
                            enum EscAction { SkipSplash, CloseDialog, Quit, Resume, CloseExplorer, CloseBook, CloseCraft, CloseVillager, CloseBuildChoice, ClosePanel, Pause, Ignore }
                            // Computed BEFORE the `&mut state.mode` match below —
                            // `p0_ui_modal_open(&self)` borrows all of `state`,
                            // which would conflict with that match's mutable
                            // borrow of the `mode` field if called from inside it.
                            let any_panel_open = state.p0_ui_modal_open();
                            // Tier 3 S9-9 carry-in — Escape drops seat 0's armed Ribbon, whatever path it takes next.
                            state.drop_armed_ribbon(0);
                            // Escape (Android Back) while Settings is open closes Settings and
                            // nothing else: back to the lobby menu or the pause menu it was opened
                            // from. It never quits the app or resumes the game from Settings.
                            let settings_closed = escape_closes_settings(&mut state.mode, &mut state.settings_panel);
                            let esc_action = if settings_closed { EscAction::Ignore } else { match &mut state.mode {
                                GameMode::Splash(_) => EscAction::SkipSplash,
                                // #7 — Loading is a single transient frame; ESC does nothing.
                                GameMode::Loading(_) => EscAction::Ignore,
                                GameMode::Menu(menu_state) => {
                                    // A dialog closes first. The Trials gallery, an
                                    // inner lobby page (world detail, Your worlds, Play
                                    // together, More to play) and an open menu take
                                    // Escape in their own draw (which got this same key
                                    // through egui): back one page, never quit. Only a
                                    // bare Home page quits (`menu::lobby_escape`).
                                    match crate::menu::lobby_escape(menu_state) {
                                        crate::menu::LobbyEscape::ClosedDialog => EscAction::CloseDialog,
                                        crate::menu::LobbyEscape::LeaveToPage => EscAction::Ignore,
                                        crate::menu::LobbyEscape::Quit => EscAction::Quit,
                                    }
                                }
                                // These panels own Back, including their nested pages.
                                GameMode::Paused { .. } if state.skin_panel.open || state.play_timing.route.open => EscAction::Ignore,
                                GameMode::Paused { .. } => EscAction::Resume,
                                GameMode::Playing => {
                                    // Layered close: Esc closes the item-search
                                    // Explorer first (leaving the inventory open);
                                    // a second Esc then closes the inventory.
                                    if state.players[0].explorer_state.is_some() {
                                        EscAction::CloseExplorer
                                    } else if state.players[0].crafting_ui.open
                                        && state.players[0].crafting_ui.book_open
                                    {
                                        // Recipe book is a layer inside the inventory:
                                        // Esc closes the book back to the grid, a second
                                        // Esc then closes the inventory.
                                        EscAction::CloseBook
                                    } else if state.players[0].crafting_ui.open {
                                        // C3d run 8 (review LOW-1) — always the
                                        // crafting arm, never the generic panel
                                        // close: its one gate pauses instead
                                        // while a Strict window is frozen.
                                        EscAction::CloseCraft
                                    } else if state.players[0].dialogue_villager.is_some() {
                                        EscAction::CloseVillager
                                    } else if state.players[0].pending_build_choice.is_some() {
                                        // Guided build-along — Esc backs out of the
                                        // "how do you want this built?" dialog
                                        // without laying anything (the plan stays
                                        // in the bag), rather than pausing behind it.
                                        EscAction::CloseBuildChoice
                                    } else if any_panel_open {
                                        // P6 audit fix — Wardrobe, Rig Studio,
                                        // Challenge Board, chest, vendor, furnace,
                                        // sign, Satoshi dialogue, Workshop painter
                                        // and the trial-outcome card all used to
                                        // fall through to Pause here: their own
                                        // Esc handlers only run on a live (non-
                                        // Paused) egui frame, and going straight
                                        // to Paused meant that frame never ran, so
                                        // the panel stayed open behind a locked,
                                        // hidden cursor. Close it instead.
                                        EscAction::ClosePanel
                                    } else if state.show_objective && crate::touch_input::is_touch_device() {
                                        state.show_objective = false;
                                        state.satoshi_brief = None;
                                        EscAction::Ignore
                                    } else {
                                        EscAction::Pause
                                    }
                                }
                            } };
                            match esc_action {
                                EscAction::Ignore => {}
                                EscAction::SkipSplash => {
                                    // Skip the cosmetic splash straight to the lobby — web too.
                                    // The splash only renders AFTER auth completes (auth.js calls
                                    // __axenstax_start post sign-in), so skipping is safe there;
                                    // this is also the manual escape hatch if the timed transition
                                    // ever stalls.
                                    state.mode = GameMode::Menu(Box::new(crate::menu::MenuState::new()));
                                }
                                EscAction::Quit => {
                                    // In a showcase, exit is a one-step dead-end to the
                                    // terminal screen — never a bare lobby (spec §10).
                                    if crate::showcase::should_dead_end_exit(&state.showcase) {
                                        state.showcase_exited = true;
                                        state.release_cursor();
                                    } else {
                                        // CP12 (CP10 review MEDIUM-1): Esc in
                                        // the lobby leaves through the one
                                        // exit function too.
                                        #[cfg(not(target_arch = "wasm32"))]
                                        if state.exit_app() {
                                            event_loop.exit();
                                        }
                                        #[cfg(target_arch = "wasm32")]
                                        event_loop.exit();
                                    }
                                    return;
                                }
                                EscAction::Resume => {
                                    // ESC while paused resumes; close the "Your
                                    // look" panel so it doesn't linger open.
                                    state.skin_panel.open = false;
                                    state.mode = GameMode::Playing;
                                    state.reset_tick_timing();
                                    // P6 audit: a panel left open behind the
                                    // pause screen (see close_topmost_ui_panel)
                                    // must keep the cursor free — capturing
                                    // unconditionally here locked it over a
                                    // still-open Wardrobe/chest/etc.
                                    if !state.p0_ui_modal_open() {
                                        state.capture_cursor();
                                    }
                                }
                                EscAction::CloseExplorer => {
                                    state.players[0].explorer_state = None;
                                    // Keep the cursor released if the inventory (or
                                    // another panel) is still open behind it.
                                    if !state.p0_ui_modal_open() {
                                        state.capture_cursor();
                                    }
                                }
                                EscAction::CloseBook => {
                                    // Close the recipe book back to the crafting grid;
                                    // the inventory stays open (cursor stays released).
                                    state.players[0].crafting_ui.book_open = false;
                                }
                                EscAction::CloseCraft => {
                                    // Keep handover's pause gate and C3d's one
                                    // reserving entry point for a crafting close.
                                    if !state.handover_blocks_world_action() {
                                        state.esc_crafting();
                                    }
                                }
                                EscAction::CloseVillager => {
                                    state.players[0].dialogue_villager = None;
                                    state.capture_cursor();
                                }
                                EscAction::CloseBuildChoice => {
                                    state.players[0].pending_build_choice = None;
                                    if !state.p0_ui_modal_open() {
                                        state.capture_cursor();
                                    }
                                }
                                EscAction::ClosePanel => {
                                    state.close_topmost_ui_panel();
                                    if !state.p0_ui_modal_open() {
                                        state.capture_cursor();
                                    }
                                }
                                EscAction::Pause => state.pause_game(),
                                EscAction::CloseDialog => {} // Already handled above
                            }
                        }
                        KeyCode::F3 => {
                            state.show_debug = !state.show_debug;
                        }
                        // #8 — F7 toggles the spawn-proof overlay (red markers on
                        // surface cells where a mob can spawn at night).
                        KeyCode::F7 => {
                            state.spawn_overlay = !state.spawn_overlay;
                        }
                        // F11 toggles borderless fullscreen (native only; the
                        // browser owns fullscreen on WASM).
                        // Native desktop: between fullscreen and the player's windowed
                        // choice (Window or Frameless); the saved mode follows, so the
                        // game reopens as it was left.
                        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
                        KeyCode::F11 => {
                            let next = window_plan::f11_target(&state.graphics, state.window.fullscreen().is_some());
                            state.graphics.set_window_mode(next);
                            GameState::apply_window_mode(&state.window, next);
                            state.graphics.save();
                        }
                        #[cfg(target_os = "android")]
                        KeyCode::F11 => {
                            let next = if state.window.fullscreen().is_some() {
                                None
                            } else {
                                Some(winit::window::Fullscreen::Borderless(None))
                            };
                            state.window.set_fullscreen(next);
                        }
                        // Menu keyboard navigation: egui handles its own keyboard nav
                        // Arrow/Enter keys are passed to egui via on_window_event above
                        _ => {}
                    }
                    state.press_key(key);
                }
                ElementState::Pressed => {} // key repeat — ignore
                ElementState::Released => {
                    state.input.key_released(key);
                }
                }
            }

            WindowEvent::MouseInput {
                state: btn_state,
                button,
                ..
            } => {
                // Chat eats mouse buttons too — otherwise a click during typing
                // (or a stuck press across the chat-close transition) registers
                // as block break/place on the next tick.
                //
                // Same stuck-state caveat as the keyboard handler: a held
                // press at chat-open time would leave left_held / right_held
                // true forever if releases were dropped here. Let releases
                // through; suppress only presses.
                if state.chat.open {
                    if matches!(btn_state, ElementState::Released) {
                        state.input.mouse_button_released(button);
                    }
                    return;
                }
                if btn_state == ElementState::Pressed {
                    match &state.mode {
                        GameMode::Splash(_) => {
                            // Click skips the cosmetic splash to the lobby — web included
                            // (auth is already complete by the time the splash renders).
                            state.mode = GameMode::Menu(Box::new(crate::menu::MenuState::new()));
                        }
                        // Menu and Pause: egui handles click detection via draw functions
                        // in update_and_render(). No manual hit-testing needed.
                        // Loading (#7) is a transient one-frame screen — ignore clicks.
                        GameMode::Menu(_) | GameMode::Paused { .. } | GameMode::Loading(_) => {
                            // egui already got this event via on_window_event above
                        }
                        GameMode::Playing => {
                            if crate::keybindings::Binding::from_mouse(button).is_some_and(|b| {
                                crate::keybindings::mouse_toggle_closes_panel(
                                    state.input.bindings(),
                                    b,
                                    state.open_toggle_panels(),
                                    state.renderer.egui.ctx.text_edit_focused(),
                                    egui_consumed,
                                )
                            }) {
                                // A mouse button bound to a panel's toggle closes that panel
                                // while it is open: the cursor is free then, so the press
                                // would never reach `InputState` below. Mouse 4 and 5 count
                                // even though egui "consumed" the press (the pointer is over
                                // the panel's window); no widget reads them.
                                state.input.mouse_button_pressed(button);
                            } else if egui_consumed {
                                // egui handled this click (e.g., crafting UI button)
                            } else if state.players[0].crafting_ui.open {
                                // Crafting UI is open but click wasn't on an egui widget
                                // (click outside = no action, egui handles slot clicks)
                            } else if state.controls_card_open {
                                // The controls card is up: a stray click outside it
                                // must NOT re-capture the cursor (the card's "Got it"
                                // button needs a free pointer). Enter / Esc also close it.
                            } else if state.scenario_end_card_up() {
                                // Scenario end-card modal is up — egui owns its
                                // "Back to Menu" button and the gamestr opt-in
                                // overlay sits on top. A stray click must NOT
                                // re-capture the cursor (which would re-lock the
                                // pointer and make both unclickable again).
                            } else if state.players[0].is_dead() {
                                // W2 — death screen up (no auto-respawn): same
                                // rule, a stray click must not re-lock the
                                // pointer away from the Respawn button.
                            } else if !state.input.cursor_captured {
                                state.capture_cursor();
                            } else if state.showcase.enabled
                                && matches!(button, winit::event::MouseButton::Left)
                            {
                                // Kiosk: a left-click collects the exhibit you're
                                // looking at (no block break / attack). The actual
                                // pick runs in the per-player raycast block, which
                                // has the eye + look ray.
                                state.collect_requested = true;
                            } else if let Some(prefix) = crate::keybindings::Binding::from_mouse(button)
                                .filter(|_| state.is_commands_enabled)
                                .and_then(|b| crate::keybindings::chat_prefix(state.input.bindings(), b))
                            {
                                // Chat or Command bound to a mouse button
                                // opens chat as its key would.
                                state.chat.open_with_prefix(prefix);
                            } else {
                                state.input.mouse_button_pressed(button);
                            }
                        }
                    }
                } else {
                    // ElementState::Released
                    state.input.mouse_button_released(button);
                }
            }

            WindowEvent::MouseWheel { delta, .. } => {
                if state.chat.open {
                    return;
                }
                if state.input.cursor_captured {
                    match delta {
                        MouseScrollDelta::LineDelta(_, y) => {
                            state.input.scroll(y);
                        }
                        MouseScrollDelta::PixelDelta(pos) => {
                            state.input.scroll(pos.y as f32 / 100.0);
                        }
                    }
                }
            }

            WindowEvent::RedrawRequested => {
                state.update_and_render();
                // CP12: the lobby's Quit or the updater's Restart went through
                // the exit function this frame.
                #[cfg(not(target_arch = "wasm32"))]
                if state.exit_now {
                    event_loop.exit();
                }
            }

            // winit delivers this on Android exactly as in the browser. The
            // TOUCH_PLATFORM test is a match guard rather than a nested `if` to
            // satisfy clippy::collapsible_match under check.sh's -D warnings;
            // on desktop the event falls through to `_` as before.
            WindowEvent::Touch(touch) if crate::touch_input::TOUCH_PLATFORM => {
                // Size, scale and "is a menu / the death screen up" are read at the
                // moment of the touch, so a stale value never mis-places a tap or
                // lets one through to the world behind a panel.
                state.sync_touch_metrics();
                state.sync_touch_gate();
                let x = touch.location.x as f32;
                let y = touch.location.y as f32;
                let id = touch.id;
                match touch.phase {
                    winit::event::TouchPhase::Started => {
                        state.touch.on_touch_start(id, x, y);
                    }
                    winit::event::TouchPhase::Moved => {
                        state.touch.on_touch_move(id, x, y);
                    }
                    winit::event::TouchPhase::Ended => state.touch.on_touch_end(id),
                    // Android ACTION_CANCEL aborts the entire gesture. An
                    // ordinary lift keeps already requested taps, a cancel
                    // must also discard pending taps, jumps and look deltas.
                    winit::event::TouchPhase::Cancelled => state.touch.release_all(),
                }
            }

            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        let Some(state) = &mut self.state else {
            return;
        };

        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
            && state.input.cursor_captured {
                state.input.mouse_moved(dx, dy);
            }
    }

    /// Drive a continuous render loop under `ControlFlow::Poll`. winit only emits
    /// `RedrawRequested` when something calls `request_redraw()`; relying on each
    /// rendered frame to re-request is fragile on the **web** backend — an
    /// input-less screen (the launch splash) stalls because no event re-kicks the
    /// chain, so its timed transition to the lobby never fires (gameplay survives
    /// only because the mouse keeps generating events). Requesting a redraw every
    /// `about_to_wait` guarantees frames keep flowing; frame pacing in
    /// `update_and_render` (native) and `requestAnimationFrame` (web) cap the rate.
    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // winit Android services pending redraws immediately while running.
        // Once paused, Poll would spin without a single frame to pace it.
        // Keep waking for AndroidShell's destroy check even with no window.
        #[cfg(target_os = "android")]
        _event_loop.set_control_flow(winit::event_loop::ControlFlow::wait_duration(
            crate::android_lifecycle::DESTROY_POLL,
        ));
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        if let (Some(state), Some(taken)) = (&mut self.state, self.geom.take_due(std::time::Instant::now()))
            && window_plan::record_geometry(&mut state.graphics, taken)
        {
            state.graphics.save();
        }
        if let Some(state) = &self.state {
            #[cfg(target_os = "android")]
            if !android_can_redraw(state.renderer.surface.is_some(), &state.window) {
                return;
            }
            state.window.request_redraw();
        }
    }
}

/// Tier 3 S2 (T §7.2) — the `standing_deeds` a desktop client launch asks for, through the one
/// shared parser (the dedicated server's: the command line wins over the environment, an empty
/// environment value is unset, anything but a whole number from 1 to 4 is an error naming the flag).
#[cfg(not(target_arch = "wasm32"))]
fn launch_standing_deeds(args: &[String], env: Option<&str>) -> Result<u8, String> {
    server_main::standing_deeds_from(args, env)
}

/// Desktop + dedicated-server entry point, called by the `src/main.rs` shim.
///
/// Was `fn main()` before the lib/bin split; behaviour is unchanged, including
/// all the `--server` / `--admin-*` / `--screenshot` argument dispatch below.
#[cfg(not(target_arch = "wasm32"))]
pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .init();

    // `--keep-world`: a home Keep's world. Dispatched before anything below
    // runs: it fixes its own data root inside the Keep's data (no migration of
    // the current directory, nothing under $HOME) and starts none of the
    // client's boot services. It never returns.
    {
        let args: Vec<String> = std::env::args().collect();
        if args.iter().any(|a| a == "--keep-world") {
            keep_world::run(&args);
        }
    }

    // Offline-first identity (login contract, Decision 2): load the cached Signet
    // identity with ZERO network, so who-you-are is known before any connection.
    // This is NOT a gate — a guest plays the whole game; sign-in is an opt-in menu
    // action layered on top. It also publishes the owner pubkey for Seam B saves.
    // First resolve the per-user data dir (and copy any legacy CWD state into
    // it) — BEFORE anything reads native state (audit 2026-09-27).
    data_dir::init();
    native_world_services();

    let args: Vec<String> = std::env::args().collect();
    // Tier 3 S10a G2b-fix item 11: a dedicated server, the operator's commands and
    // the headless tools dispatch below with no player identity: no startup gate,
    // no phone prompt, no cleanup of the player's sign-in.
    if persona_gate::starts_player_identity(&args) {
        native_identity_services();
    }

    // D3 — `--solo-hosted`: single-player runs through a local, network-silent
    // server (opt-in; the default stays standalone). Refused with `--no-lend`
    // before anything starts.
    let local_routing = match local_routing::from_args(&args) {
        Ok(routing) => routing,
        Err(why) => {
            log::error!("{why}");
            eprintln!("axenstax-engine: {why}");
            std::process::exit(2);
        }
    };
    if local_routing == local_routing::LocalRouting::SoloHosted {
        log::info!("--solo-hosted: single-player runs through a local server");
    }
    // D1 — `--no-lend`: a host's embedded server keeps its own copy of the
    // world instead of borrowing the host's (`sim_lend`). The one-release
    // escape hatch if lending misbehaves; the dedicated server is unaffected.
    if args.iter().any(|a| a == "--no-lend") {
        hosted_server::set_no_lend(true);
        log::warn!("--no-lend: hosting keeps a second copy of the world (pre-D1 behaviour)");
    }
    // B2a — `--chunk-sync <mode>`: which chunks a host pushes to its joiners.
    chunk_push::configure_from_args(&args);

    // Headless dedicated server (Docker). Runs the authoritative simulation +
    // WebSocket accept loop with NO window/renderer, then returns. Everything
    // below (event loop, GPU) is skipped. See server_main.rs.
    // Server-identity provisioning subcommands (one-shot, native-only). Each
    // builds its own async runtime, does its work, and returns. See server_main.
    if args.iter().any(|a| a == "--pair-server") {
        server_main::run_pair(&args);
        return;
    }
    if args.iter().any(|a| a == "--refresh-delegation") {
        server_main::run_refresh(&args);
        return;
    }
    if args.iter().any(|a| a == "--show-connect") {
        server_main::run_show_connect(&args);
        return;
    }
    if args.iter().any(|a| a == "--admin") {
        server_main::run_admin(&args);
        return;
    }
    if args.iter().any(|a| a == "--admin-publish") {
        server_main::run_admin_publish(&args);
        return;
    }
    if args.iter().any(|a| a == "--admin-sign") {
        server_main::run_admin_sign(&args);
        return;
    }

    if args.iter().any(|a| a == "--server") {
        server_main::run(&args);
        return;
    }

    if args.iter().any(|a| a == "--screenshot") {
        run_screenshot(&args);
        return;
    }

    if args.iter().any(|a| a == "--shot-lobby") {
        run_shot_lobby(&args);
        return;
    }

    if args.iter().any(|a| a == "--shot-signin") {
        run_shot_signin(&args);
        return;
    }

    if args.iter().any(|a| a == "--shot-painter") {
        run_shot_painter(&args);
        return;
    }

    if args.iter().any(|a| a == "--shot-workshop") {
        run_shot_workshop(&args);
        return;
    }

    if args.iter().any(|a| a == "--shot-3p") {
        run_shot_3p(&args);
        return;
    }

    if args.iter().any(|a| a == "--dump-textures") {
        run_dump_textures(&args);
        return;
    }

    // Tier 3 S2 (T §7.2) — the host's `standing_deeds` for a standalone game, a lending host, a
    // `--no-lend` host and an online host (all this one client): `--standing-deeds N`, else
    // `AXENSTAX_STANDING_DEEDS`. The client has no `--pace`; a bad value is handled as a bad
    // `--solo-hosted` launch is: logged, printed, exit 2, before a window opens.
    let standing_deeds = match launch_standing_deeds(&args, std::env::var("AXENSTAX_STANDING_DEEDS").ok().as_deref()) {
        Ok(n) => n,
        Err(why) => {
            log::error!("{why}");
            eprintln!("axenstax-engine: {why}");
            std::process::exit(2);
        }
    };

    log::info!("Axe'n'Stax -- Prototype (Step 19: Splash + World Management)");
    log::info!("Controls: WASD=move, Mouse=look, LClick=break, RClick=place");
    log::info!("          1-9 or Scroll=select block, Space=jump, Ctrl=sprint, Shift=sneak");
    log::info!("          Double-tap Space=toggle flight, F3=debug, Escape=quit");

    // Kick the version check off before the window exists, so the answer is
    // usually ready by the time the lobby first draws. Deliberately placed
    // AFTER the `--server` / `--admin-*` / `--screenshot` dispatch above: a
    // dedicated server or a CI screenshot run has no lobby to show it in and
    // should not be making the request at all.
    //
    // Non-blocking, and a no-op when AXENSTAX_NO_UPDATE_CHECK is set. The signed
    // release feed is read from the player's own relay list.
    update_check::start_once(crate::graphics_settings::GraphicsSettings::load().online_relays);

    let event_loop = EventLoop::new().unwrap();
    drive_event_loop(event_loop, local_routing, standing_deeds);
}

/// Boot steps every native CLIENT entry point shares, run once the data root is
/// fixed ([`android_main`] via `data_dir::init_at`; [`run`] calls the two halves
/// itself, the identity half only for an interactive start). Android has no
/// argument dispatch, so it always runs both.
#[cfg(target_os = "android")]
fn native_boot_services() {
    native_world_services();
    native_identity_services();
}

/// The boot steps that are about worlds, not the player: run for every native start.
#[cfg(not(target_arch = "wasm32"))]
fn native_world_services() {
    // P3: the bounded startup sweep of inert handover imports (no handover
    // session exists yet in this process).
    #[cfg(not(target_arch = "wasm32"))]
    handover_game::sweep_inert_imports(None);
    // CP9: every retired world whose Committed isn't proven published yet
    // gets its exact retry from the record (the world itself stays refused).
    // CP10: and every import past its PreparedAck that isn't Activated yet
    // goes back to waiting for its Committed (from its durable receipt).
    // CP13: both only for records this install's handover ledger lists.
    #[cfg(not(target_arch = "wasm32"))]
    handover::live::resumer::Resumer::global().boot(
        &save::worlds_root(),
        &crate::data_dir::data_root().join("handover").join("imports"),
        &handover::ledger::Ledger::install(),
    );
    // CP18: an import Activated before this start (or whose move a crash
    // interrupted) moves into the worlds folder now (main thread).
    #[cfg(not(target_arch = "wasm32"))]
    handover_game::promote_activated_imports();

    // Retired in-game feedback: delete the files it left in the profile
    // directory (the same `profile/` the Signet identity uses).
    #[cfg(not(target_arch = "wasm32"))]
    crate::retired_files::remove_retired_mailbox_files(&crate::data_dir::profile_dir());
}

/// The player's identity services: the startup gate on the cached sign-in, the
/// persona's stores and the contacts sync. Never run for a non-interactive mode
/// (`persona_gate::starts_player_identity`).
#[cfg(not(target_arch = "wasm32"))]
fn native_identity_services() {
    let identity = signet::native_signer::init_identity();
    match identity.npub() {
        Some(npub) => log::info!("Signed in as {npub} (cached identity, offline)"),
        None => log::info!("Playing as guest — sign-in is optional"),
    }

    // Tier 3 S10a: carry the old Signet blocks and copy the old contacts, Keeps
    // and servers into the signed-in persona's folder, before anything reads one.
    #[cfg(not(target_arch = "wasm32"))]
    crate::persona_store::boot(&crate::data_dir::data_root(), crate::keeps::unix_now());

    // Signet contacts sync: boot fetch + the 15-minute loop, on its own
    // worker thread (never the frame thread).
    #[cfg(not(target_arch = "wasm32"))]
    crate::signet_contacts::init();
}

/// Shared tail of every native entry point: set the control flow and hand the
/// loop our [`App`]. Desktop and Android differ in how the `EventLoop` is
/// constructed (Android must thread the `AndroidApp` through
/// `with_android_app`) and in one wrapper: on Android the `App` runs inside
/// `android_lifecycle::AndroidShell`, which ends the loop (after the exit
/// function's save) when the activity is being destroyed.
#[cfg(not(target_arch = "wasm32"))]
fn drive_event_loop(event_loop: EventLoop<()>, local_routing: crate::local_routing::LocalRouting, standing_deeds: u8) {
    event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
    let mut app = App::new(local_routing, standing_deeds);
    #[cfg(target_os = "android")]
    event_loop
        .run_app(&mut crate::android_lifecycle::AndroidShell::new(&mut app))
        .unwrap();
    #[cfg(not(target_os = "android"))]
    event_loop.run_app(&mut app).unwrap();
}

/// Android entry point — the symbol `NativeActivity` looks for after
/// `dlopen()`ing `libaxenstax_engine.so` (see `android.app.lib_name` in
/// tools/packaging/android/AndroidManifest.xml).
///
/// What differs from [`run`]:
///
/// 1. **Logging** goes to logcat via `android_logger`; `env_logger` writes to a
///    stdout nothing reads in an APK.
/// 2. **The data root** is the app's private storage, set explicitly
///    (`data_dir::init_at`) — an app process has no HOME/XDG to resolve from.
/// 3. **No argument dispatch.** `--server`, `--admin-*` and `--screenshot` are
///    desktop/CI affordances; an Activity is launched by intent, not argv.
/// 4. **No update check and no updater.** The version check and the in-place
///    AppImage updater are desktop affordances; an APK is updated by
///    reinstalling (and, on a parent-managed tablet, by the guardian's grant).
///    `self_update` is additionally gated on a running AppImage.
/// 5. **The event loop is built from the `AndroidApp`**; `EventLoop::new()`
///    cannot reach the activity.
/// 6. **The process ends with the game.** winit builds one event loop per
///    process, so a second `android_main` in a cached process could never
///    start. The drop guard below ends the process (SIGKILL) as this function
///    ends: after the loop returned and the game state dropped, so after the
///    exit function's save (lobby Quit or Back, or the activity's destroy flag),
///    or while a panic unwinds. Nothing ends it on a timer. See
///    `android_lifecycle.rs`.
///
/// `unsafe(no_mangle)`: edition 2024 classes symbol-affecting attributes as
/// unsafe (we assert the exported name collides with nothing in the link).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: android_activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("axenstax"),
    );
    log::info!("Axe'n'Stax {} starting on Android", env!("CARGO_PKG_VERSION"));

    // A panic's message reaches logcat through the default hook's stderr, which
    // android-activity forwards from another thread, and its own panic log runs
    // only after this function returns; the guard below ends the process before
    // either, so log the panic straight to logcat first.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("{info}");
        default_hook(info);
    }));

    // Dropped last, however this function ends: once the game has ended (the
    // loop returned after the exit function's save and the game state dropped,
    // the event loop could not be built, or a panic is unwinding), the process
    // ends, so the next launch is a cold start (android_lifecycle.rs).
    let _end_process = crate::android_lifecycle::EndOnDrop::new(crate::android_lifecycle::end_process);

    // The web build reads `navigator.maxTouchPoints`; on Android the answer is
    // simply "yes". This drives `controls_visible()`, which shows the on-screen
    // controls immediately rather than waiting for a first tap.
    crate::touch_input::set_touch_device(true);

    // Every native state path hangs off `data_dir::data_root()`, and a few
    // older ones are still CWD-relative. An Android process starts at "/",
    // which is not writable, so set BOTH to the app's private storage: the
    // data root explicitly, and the cwd as a backstop for anything relative.
    match app.internal_data_path() {
        Some(dir) => {
            data_dir::init_at(dir.clone());
            match std::env::set_current_dir(&dir) {
                Ok(()) => log::info!("working directory set to {dir:?}"),
                Err(e) => log::error!("could not set working directory to {dir:?}: {e}"),
            }
        }
        // Saves will fail, but the game should still boot far enough to be
        // debuggable — a loud log beats a silent failure to launch.
        None => log::error!("no internal_data_path — saves and settings will not persist"),
    }

    native_boot_services();

    let event_loop = match EventLoop::builder().with_android_app(app).build() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            // `RecreationAttempt` cannot happen now the process ends with its
            // game. Should it, return rather than panic: the drop guard above
            // ends this process and the next launch is a cold start.
            log::error!("failed to build Android event loop: {e}");
            return;
        }
    };
    // No argument dispatch on Android: always standalone single-player. An APK has no command line
    // and no environment to set `standing_deeds` from, so it starts at the default (the hosting
    // panel still changes it for the session).
    drive_event_loop(event_loop, crate::local_routing::LocalRouting::Standalone, crate::places::standing::DEFAULT_STANDING_DEEDS);
}


/// Build a deterministic sample lobby (world list) for screenshot iteration.
#[cfg(not(target_arch = "wasm32"))]
fn sample_menu_state() -> crate::menu::MenuState {
    use crate::save::{WorldEntry, WorldMeta};
    let mk = |name: &str, desc: &str, mode: &str, version: u32, cloud: bool, secs_ago: u64, size: u64| {
        let mut meta = WorldMeta::new(name);
        meta.description = desc.to_string();
        meta.game_mode = mode.to_string();
        meta.pure_survival = mode == "survival";
        meta.ever_creative = mode == "creative";
        meta.version = version;
        meta.cloud_save = cloud;
        WorldEntry {
            folder_name: crate::save::sanitize_folder_name(name),
            meta,
            last_played: std::time::SystemTime::now() - std::time::Duration::from_secs(secs_ago),
            lobby_stamp: None,
            size_bytes: size,
            cloud_only: false,
        }
    };
    let mut state = crate::menu::MenuState::new();
    state.worlds = vec![
        mk("My Castle", "A big base by the river", "survival", 12, true, 7_200, 3_400_000),
        mk("Sky City", "Floating islands build", "creative", 3, false, 86_400, 1_100_000),
        mk("Cave Base", "Deep diamond mine", "survival", 47, true, 600, 8_900_000),
        mk("Redstone Lab", "", "creative", 8, false, 3_600, 2_200_000),
        mk("Jungle Hideout", "New world", "survival", 1, true, 120, 540_000),
    ];
    state.selected = None;
    state.world_page = 0;
    state
}

/// Headless lobby screenshot mode: render the world list at several screen sizes
/// to PNGs, for visual iteration without opening a window.
/// `--shot-lobby [out_dir] [--empty]` also covers the empty world list;
/// `--page home|worlds|together|stash` and `--select <n>` pick the page and
/// open a world's page. Sizes: tv 1920x1080, desktop, tablet and phone.
/// `--gallery`, `--hero <key>`, `--album`, `--fixture-postcards` and
/// `--fixture-unlocks <name>` capture the Trials gallery (see below).
#[cfg(not(target_arch = "wasm32"))]
fn run_shot_lobby(args: &[String]) {
    let out_dir = args
        .iter()
        .position(|a| a == "--shot-lobby")
        .and_then(|i| args.get(i + 1))
        .filter(|a| !a.starts_with("--"))
        .cloned()
        .unwrap_or_else(|| "/tmp/lobby-shots".to_string());
    std::fs::create_dir_all(&out_dir).ok();

    let textures = crate::texture_gen::generate_textures();
    let mut sizes = vec![("tv", 1920u32, 1080u32), ("desktop", 1280, 800), ("tablet", 834, 1112), ("phone", 390, 844)];
    // `--page home|worlds|together|stash` picks the lobby page; `--select <n>`
    // opens world n's page (on Your worlds); `--size WxH` takes one custom
    // size (a tall one shows the bottom of a scrolling page).
    let arg_after = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    if let Some((w, h)) = arg_after("--size").as_deref().and_then(|v| v.split_once('x'))
        && let (Ok(w), Ok(h)) = (w.parse(), h.parse())
    {
        sizes = vec![("custom", w, h)];
    }
    let page = match arg_after("--page").as_deref() {
        Some("worlds") => crate::menu::LobbyPage::Worlds,
        Some("together") => crate::menu::LobbyPage::PlayTogether,
        Some("stash") => crate::menu::LobbyPage::Stash,
        _ => crate::menu::LobbyPage::Home,
    };
    let select = arg_after("--select").and_then(|n| n.parse::<usize>().ok());
    for (name, w, h) in sizes {
        let mut renderer = pollster::block_on(Renderer::new_headless(w, h, &textures));
        let mut menu = sample_menu_state();
        menu.page = page;
        if let Some(n) = select {
            menu.page = crate::menu::LobbyPage::Worlds;
            menu.selected = Some(n);
        }
        if args.iter().any(|arg| arg == "--empty") {
            menu.worlds.clear();
            menu.selected = None;
        }
        // `--fixture-together` fills Play together with made-up friends,
        // servers and Keeps (in memory only; nothing is written). Signed in is
        // a cached identity in the data dir: point `AXENSTAX_DATA_DIR` at a
        // scratch dir holding `profile/signet_identity.json`.
        if args.iter().any(|arg| arg == "--fixture-together") {
            fixture_together(&mut menu);
        }
        // Block icons on the gallery cards need the atlas uploaded (the headless
        // renderer skips it).
        renderer.egui.upload_block_textures(&renderer.device, &renderer.queue, &textures, 16);
        // `--hero <key>` opens that trial's hero view (e.g. `ch:smelt`,
        // `race:sprint`); `--gallery` opens the shelves; `--album` the postcard
        // album; none of them shows the lobby. `--fixture-postcards` swaps the
        // profile's bests and postcards for made-up ones (nothing is written).
        // `--fixture-unlocks <fresh|started|several>` swaps in a made-up unlock
        // state (see `trials_gallery::fixture_bests`); combine it with
        // `--fixture-postcards` for postcards too.
        let fixtures = args.iter().any(|a| a == "--fixture-postcards");
        let unlock_fixture = args
            .iter()
            .position(|a| a == "--fixture-unlocks")
            .and_then(|i| args.get(i + 1))
            .cloned();
        let open_gallery = |g: &mut crate::trials_gallery_ui::GalleryState| {
            if fixtures || unlock_fixture.is_some() {
                let bests = crate::trials_gallery::fixture_bests(unlock_fixture.as_deref().unwrap_or("fresh"));
                let postcards = if fixtures {
                    crate::trials_gallery::postcards_matching(&bests, crate::postcard::fixtures())
                } else {
                    Vec::new()
                };
                g.open_with(bests, postcards);
            } else {
                g.open();
            }
        };
        if let Some(key) = args.iter().position(|a| a == "--hero").and_then(|i| args.get(i + 1)) {
            open_gallery(&mut menu.trials_gallery);
            menu.trials_gallery.focus_hero(key);
        } else if args.iter().any(|a| a == "--album") {
            open_gallery(&mut menu.trials_gallery);
            menu.trials_gallery.open_album();
        } else if args.iter().any(|a| a == "--gallery") {
            open_gallery(&mut menu.trials_gallery);
        }
        let path = format!("{out_dir}/lobby-{name}.png");
        // Two passes: egui measures on the first, and the gallery's card
        // lift animation settles.
        for _ in 0..2 {
            renderer.render_menu_to_png(&path, |ctx| {
                let _ = crate::menu::draw_main_menu(ctx, &mut menu);
            });
        }
    }
    log::info!("Lobby shots written to {out_dir}");
}

/// Made-up friends, servers and Keeps for the `--shot-lobby --fixture-together`
/// screenshots (in memory only).
#[cfg(not(target_arch = "wasm32"))]
fn fixture_together(menu: &mut crate::menu::MenuState) {
    use crate::contacts::{AddedVia, Contact};
    let friend = |name: Option<&str>, tier: crate::comms::Tier| Contact {
        pubkey: nostr::Keys::generate().public_key().to_bytes(),
        display_name: name.map(str::to_string),
        tier,
        scope: crate::contacts::Scope::Own,
        runtime_pubkey: None,
        added_via: AddedVia::Paste,
        added_at: 1_700_000_000,
        last_joined: None,
    };
    menu.contacts = vec![
        friend(Some("Rowan"), crate::comms::Tier::Kith),
        friend(Some("Ada the Builder with a very long name indeed"), crate::comms::Tier::Kin),
        friend(None, crate::comms::Tier::Ken),
    ];
    menu.my_servers.entries = vec![crate::my_servers::MyServerEntry {
        operator_npub: nostr::ToBech32::to_bech32(&nostr::Keys::generate().public_key()).unwrap_or_default(),
        name: "Maple Hall".to_string(),
        last_endpoint: "203.0.113.7:7700".to_string(),
        last_joined_unix: 1_700_000_000,
        favourite: true,
        privacy_ack: None,
    }];
    let hex = |b: u8| format!("{b:02x}").repeat(32);
    let now = crate::keeps::unix_now();
    menu.keeps = vec![
        crate::keeps::Keep { host_key: hex(0xab), secret: hex(0x01), name: "Dragon's Keep".to_string(), last_joined: now - 7_200 },
        crate::keeps::Keep { host_key: hex(0xcd), secret: hex(0x02), name: "Keep cd cd cd".to_string(), last_joined: now - 3 * 86_400 },
    ];
}

/// Dump the procedural default pack to editable PNGs, one per texture key.
/// `--dump-textures [out_dir]` (default `/tmp/axenstax-default-pack`). This is
/// the canonical default-pack producer for the texture-pack pipeline (P1): edit
/// a dumped PNG and a later pack loader (P2) overrides that layer by name.
#[cfg(not(target_arch = "wasm32"))]
fn run_dump_textures(args: &[String]) {
    let out_dir = args
        .iter()
        .position(|a| a == "--dump-textures")
        .and_then(|i| args.get(i + 1))
        .filter(|a| !a.starts_with("--"))
        .cloned()
        .unwrap_or_else(|| "/tmp/axenstax-default-pack".to_string());
    match crate::texture_registry::dump_textures(std::path::Path::new(&out_dir)) {
        Ok(n) => log::info!("Dumped {n} default-pack PNGs to {out_dir}"),
        Err(e) => log::error!("texture dump failed: {e}"),
    }
}

/// Headless render of the native Signet sign-in dialog (the QR + paste screen),
/// for UX iteration without a window. `--shot-signin [out_path]`. Injects a
/// sample `AwaitingScan` status so the QR renders with **no network** (the live
/// handshake is the device boundary).
#[cfg(not(target_arch = "wasm32"))]
fn run_shot_signin(args: &[String]) {
    let out_path = args
        .iter()
        .position(|a| a == "--shot-signin")
        .and_then(|i| args.get(i + 1))
        .filter(|a| !a.starts_with("--"))
        .cloned()
        .unwrap_or_else(|| "/tmp/signin-dialog.png".to_string());

    // A realistic-length nostrconnect:// URI (random app pubkey) so the QR's
    // module density matches a live one.
    let sample_uri = "nostrconnect://b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3?relay=wss%3A%2F%2Frelay.trotters.cc&metadata=%7B%22name%22%3A%22Axe%27n%27Stax%22%7D".to_string();
    crate::native_signin::preview_awaiting_scan(sample_uri);

    let textures = crate::texture_gen::generate_textures();
    let mut renderer = pollster::block_on(Renderer::new_headless(1280, 800, &textures));
    let mut menu = sample_menu_state();
    menu.dialog = crate::menu::MenuDialog::SignIn {
        paste_uri: String::new(),
        show_paste: true,
    };
    // egui auto-sizes a Window over two frames (frame 1 measures, frame 2
    // positions). The renderer's Context persists between calls, so render twice
    // — the second capture has the dialog correctly sized + centred.
    for _ in 0..2 {
        renderer.render_menu_to_png(&out_path, |ctx| {
            let _ = crate::menu::draw_main_menu(ctx, &mut menu);
        });
    }
    log::info!("Sign-in dialog shot written to {out_path}");
}

/// Spec 40 — headless render of the Workshop face-painter panel, for UX iteration
/// without a window. `--shot-painter [out_path]`. Seeds the painter from a flower's
/// current texture and paints a few cells so the grid + palette + faces are visible.
#[cfg(not(target_arch = "wasm32"))]
fn run_shot_painter(args: &[String]) {
    let out_path = args
        .iter()
        .position(|a| a == "--shot-painter")
        .and_then(|i| args.get(i + 1))
        .filter(|a| !a.starts_with("--"))
        .cloned()
        .unwrap_or_else(|| "/tmp/workshop-painter.png".to_string());

    let registry = BlockRegistry::new();
    let textures = crate::texture_gen::generate_textures();
    let mut renderer = pollster::block_on(Renderer::new_headless(1280, 800, &textures));

    let mut painter = crate::workshop_painter::WorkshopPainterUi::new();
    painter.open_for(
        crate::workshop_painter::PaintTarget::Block(crate::block::CORNFLOWER),
        &textures,
        &registry,
    );
    // Paint a small motif on the Top face so the grid clearly shows editing.
    painter.selected = 5; // yellow
    for x in 5..11 {
        painter.paint_cell(0, x, 5);
        painter.paint_cell(0, x, 10);
    }
    painter.selected = 9; // blue
    for y in 6..10 {
        painter.paint_cell(0, 5, y);
        painter.paint_cell(0, 10, y);
    }

    let viewport = crate::screen::ViewportRect { x: 0, y: 0, width: 1280, height: 800 };
    renderer.render_menu_to_png(&out_path, |ctx| {
        let _ = crate::workshop_painter::draw_workshop_painter(ctx, &viewport, &mut painter);
    });
    log::info!("Workshop painter shot written to {out_path}");
}

/// Spec 40 — headless render of the in-world Workshop: the void floor with a couple
/// of INFLATED mannequins (a block + a mob) placed on it, proving the inflated
/// working-copy render. `--shot-workshop [out_path]`.
#[cfg(not(target_arch = "wasm32"))]
fn run_shot_workshop(args: &[String]) {
    let out_path = args
        .iter()
        .position(|a| a == "--shot-workshop")
        .and_then(|i| args.get(i + 1))
        .filter(|a| !a.starts_with("--"))
        .cloned()
        .unwrap_or_else(|| "/tmp/workshop-inworld.png".to_string());

    let registry = BlockRegistry::new();
    let mut world = World::new();
    world.is_workshop = true;
    let textures = crate::texture_gen::generate_textures();
    let mut renderer = pollster::block_on(Renderer::new_headless(1280, 720, &textures));

    // Void floor around origin.
    let biome_gen = crate::biome::BiomeGenerator::new(1, crate::biome::Generator::V2);
    for dx in -3..=3 {
        for dz in -3..=3 {
            world.generate_column(dx, dz, &biome_gen);
            crate::lighting::run_initial_pass_for_column(&mut world, dx, dz, &registry);
        }
    }
    let floor = crate::workshop::WORKSHOP_FLOOR_Y;

    // Two inflated projects on the floor: a flower block and a cow mob.
    let b = world.workshop.add(
        crate::workshop::WorkshopTarget::Block(crate::block::CORNFLOWER),
        crate::workshop::WorkshopMode::Reskin,
        [0, floor, 0],
    );
    for _ in 0..4 {
        world.workshop.get_mut(b).unwrap().pump();
    }
    // Phase 3 — lock the balloon at ×4 and paint/sculpt it so the headless shot
    // shows the in-world editor's output (not just an inflated cube).
    if let Some(proj) = world.workshop.get_mut(b) {
        proj.blow_up = Some(crate::workshop::BlowUp {
            phase: crate::workshop::BlowUpPhase::Locked,
            charge: crate::workshop::BLOW_UP_CHARGE_TICKS,
            collapse_left: 0,
            collapse_from: 4.0,
            corner: [0, floor, 0],
            held_this_tick: false,
        });
        // A solid copy of the source block, then bold strokes that read clearly
        // from any angle: a red band wrapped around all four sides (AllSides
        // rotation), a yellow top cap, and a carved-out top corner (sculpt).
        use crate::block::{WALLPAPER_RED, WALLPAPER_YELLOW};
        use crate::workshop::{EditOp, EditSymmetry};
        let mut buf = crate::workshop::EditBuffer::solid(crate::block::CORNFLOWER);
        // Red band at mid-height around every side (one stroke per column, the
        // 4-fold symmetry carries it to all four faces).
        for x in 0..16 {
            for y in 6..10 {
                buf.apply([x, y, 0], EditOp::Paint(WALLPAPER_RED), EditSymmetry::AllSides);
            }
        }
        // Yellow top cap.
        for x in 0..16 {
            for z in 0..16 {
                buf.apply([x, 15, z], EditOp::Paint(WALLPAPER_YELLOW), EditSymmetry::Off);
            }
        }
        // Carve a 4×4×4 notch out of the top-front-left corner (visible sculpt).
        for x in 0..4 {
            for y in 12..16 {
                for z in 0..4 {
                    buf.apply([x, y, z], EditOp::Carve, EditSymmetry::Off);
                }
            }
        }
        proj.edit = Some(buf);
    }
    let m = world.workshop.add(
        crate::workshop::WorkshopTarget::Mob(crate::mob::MobType::Cow),
        crate::workshop::WorkshopMode::Reskin,
        [3, floor, 0],
    );
    for _ in 0..2 {
        world.workshop.get_mut(m).unwrap().pump();
    }

    // Mesh the floor chunks.
    for (cx, cy, cz) in world.chunk_positions().collect::<Vec<_>>() {
        let meshes = build_chunk_meshes(cx, cy, cz, &world, &registry);
        renderer.upload_chunk((cx, cy, cz), &meshes);
    }
    // Build + upload the in-world mannequins (the entity pass draws them).
    let mannequins = crate::entity_model::build_workshop_inworld_vertices(&world, &registry, 0.0, false);
    renderer.upload_entity_vertices(0, &mannequins);
    log::info!("Workshop in-world: {} mannequin vertices", mannequins.len());

    // Camera: stand back from the two projects and look at the floor.
    let eye = glam::Vec3::new(-2.0, floor as f32 + 4.5, 7.0);
    let target = glam::Vec3::new(1.5, floor as f32 + 2.0, 0.0);
    let proj = glam::camera::rh::proj::directx::perspective(70.0_f32.to_radians(), 1280.0 / 720.0, 0.1, 300.0);
    let view = glam::camera::rh::view::look_at_mat4(eye, target, glam::Vec3::Y);
    let camera_uniform = CameraUniform {
        view_proj: (proj * view).to_cols_array_2d(),
        camera_pos: [eye.x, eye.y, eye.z, 0.0],
        sun_dir: [0.3, 1.0, 0.5, 1.0],
        fog: crate::camera::default_fog(),
        params: [1.0, 0.0, 0.0, 0.0],
        cam_right: [1.0, 0.0, 0.0, 0.0],
        cam_up: [0.0, 1.0, 0.0, 0.0],
        bloom_origin: crate::camera::BLOOM_ORIGIN_OFF,
        bloom_grid: crate::camera::BLOOM_GRID_NEUTRAL,
        carried: crate::camera::CARRIED_LIGHTS_OFF,
    };
    renderer.update_camera(0, &camera_uniform);
    renderer.render_to_png(&out_path);
    log::info!("Workshop in-world shot written to {out_path}");
}

/// Headless screenshot mode: generate world, render one frame, save PNG, exit.
/// Optional --hud uses the actual survival HUD; --time, --width and --height
/// select bounded in-world visual previews without a window or saved world.
/// --mob <species|satoshi> previews a live mob on a small grass pad; --angle and
/// --walk-tick select its facing and walk pose without running the simulation.
#[cfg(not(target_arch = "wasm32"))]
fn run_screenshot(args: &[String]) {
    // Parse optional output path: --screenshot [path]
    let default_path = "screenshot.png".to_string();
    let output_path = args
        .iter()
        .position(|a| a == "--screenshot")
        .and_then(|i| args.get(i + 1))
        .filter(|a| !a.starts_with("--"))
        .unwrap_or(&default_path);

    log::info!("Axe'n'Stax -- Headless screenshot mode");
    log::info!("Output: {output_path}");

    let number = |flag: &str, fallback: u32, min: u32, max: u32| {
        args.iter().position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(fallback).clamp(min, max)
    };
    let width = number("--width", 1280, 320, 3840);
    let height = number("--height", 720, 240, 2160);
    let world_time = number("--time", 6000, 0, 23_999);
    let show_hud = args.iter().any(|a| a == "--hud");
    let preview_name = args.iter().position(|a| a == "--mob").map(|i| {
        args.get(i + 1).expect("--mob requires a species id or satoshi")
    });
    let preview_satoshi = preview_name.is_some_and(|name| name == "satoshi");
    let preview_mob = preview_name.map(|name| {
        if preview_satoshi { crate::mob::MobType::Villager } else {
            crate::mob::MobType::from_name(name).expect("--mob requires a recognised species id")
        }
    });
    let mut world = World::new();
    let biome_gen = crate::biome::BiomeGenerator::new(42, crate::biome::Generator::V2);

    let textures = crate::texture_gen::generate_textures();
    let mut renderer = pollster::block_on(Renderer::new_headless(width, height, &textures));

    // Generate terrain around origin
    let render_dist = 6; // smaller for speed
    log::info!("Generating terrain ({} chunk radius)...", render_dist);
    let registry = crate::block::BlockRegistry::new();
    if preview_mob.is_some() {
        for x in -6..=6 {
            for z in -6..=6 {
                world.set_block(x, 63, z, block::GRASS);
            }
        }
        for x in -1..=0 {
            for z in -1..=0 {
                crate::lighting::run_initial_pass_for_column(&mut world, x, z, &registry);
            }
        }
    } else {
        for dx in -render_dist..=render_dist {
            for dz in -render_dist..=render_dist {
                world.generate_column(dx, dz, &biome_gen);
                crate::lighting::run_initial_pass_for_column(&mut world, dx, dz, &registry);
            }
        }
    }

    // Owner-inbox #18 — register the built-in flower micro-models so the
    // headless screenshot is faithful to the in-game micro pass (natural flowers
    // render as 3D shells via `render_to_png`'s micro pass + `sync_micro_models`).
    world.load_bundled_micro_models(&registry);

    // Mesh all chunks
    let positions: Vec<_> = world.chunk_positions().collect();
    let mut meshed = 0;
    for (cx, cy, cz) in positions {
        let meshes = build_chunk_meshes(cx, cy, cz, &world, &registry);
        if !meshes.opaque.vertices.is_empty() {
            meshed += 1;
        }
        renderer.upload_chunk((cx, cy, cz), &meshes);
    }
    log::info!("Meshed {meshed} chunks.");

    // Find spawn height
    let mut spawn_y = 80;
    while spawn_y > 0 && world.get_block(0, spawn_y, 0) == block::AIR {
        spawn_y -= 1;
    }
    let spawn_y = spawn_y as f32 + 1.0;

    // Position camera looking across the terrain at a slight angle
    let (eye, target) = if let Some(kind) = preview_mob {
        let h = crate::mob::mob_def(kind).height.max(0.7);
        let target = glam::Vec3::new(0.0, 64.0 + h * 0.50, 0.0);
        let eye = glam::Vec3::new(2.0, 64.0 + h * 0.65 + 0.75, -3.3);
        let zoom = number("--zoom", 100, 50, 300) as f32 / 100.0;
        (target + (eye - target) / zoom, target)
    } else {
        (glam::Vec3::new(8.0, spawn_y + 12.0, 8.0),
            glam::Vec3::new(0.0, spawn_y - 2.0, -20.0))
    };
    let aspect = width as f32 / height as f32;

    let view = glam::camera::rh::view::look_at_mat4(eye, target, glam::Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(70.0_f32.to_radians(), aspect, 0.1, 300.0);
    let view_proj = proj * view;

    let mut camera_uniform = CameraUniform {
        view_proj: view_proj.to_cols_array_2d(),
        camera_pos: [eye.x, eye.y, eye.z, 0.0],
        sun_dir: [0.3, 1.0, 0.5, 1.0],
        fog: crate::camera::default_fog(),
        params: [1.0, 0.0, 0.0, 0.0],
        cam_right: [1.0, 0.0, 0.0, 0.0],
        cam_up: [0.0, 1.0, 0.0, 0.0],
        bloom_origin: crate::camera::BLOOM_ORIGIN_OFF,
        bloom_grid: crate::camera::BLOOM_GRID_NEUTRAL,
        carried: crate::camera::CARRIED_LIGHTS_OFF,
    };
    if args.iter().any(|a| a == "--time") {
        let sky = crate::camera::Sky::at(world_time);
        let (r, g, b) = crate::camera::sky_color(sky.brightness);
        renderer.sky_color = [r as f32, g as f32, b as f32];
        sky.apply(&mut camera_uniform, sky.brightness, 1.0);
    }
    // Test hook: `--bloom <level>` forces every bloom cell to that level
    // (0 = grey, 1 = vivid) so the colour grade can be looked at.
    if let Some(level) = args
        .iter()
        .position(|a| a == "--bloom")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<f32>().ok())
    {
        crate::bloom::present::force_flat(&mut camera_uniform, level, 0.0);
    }
    renderer.update_camera(0, &camera_uniform);

    // Owner-inbox #18 — upload the per-type baked micro-model shells so the
    // headless screenshot's micro pass can draw them.
    renderer.sync_micro_models(&world.micro_registry);

    if let Some(kind) = preview_mob {
        let ticks = number("--walk-tick", 0, 0, 10_000);
        let angle = number("--angle", 0, 0, 359) as f32;
        let mut ecs = hecs::World::new();
        let id = crate::entity::spawn_mob(&mut ecs, kind, glam::Vec3::new(0.0, 64.0, 0.0));
        if preview_satoshi {
            ecs.insert_one(id, crate::satoshi::SatoshiMarker).unwrap();
        }
        ecs.get::<&mut crate::mob_ai::MobAi>(id).unwrap().facing = angle.to_radians() - std::f32::consts::FRAC_PI_2;
        if args.iter().any(|a| a == "--walk-tick") {
            ecs.get::<&mut crate::entity::Velocity>(id).unwrap().0.x = 1.0;
        }
        if args.iter().any(|a| a == "--baby") {
            ecs.insert_one(id, crate::breeding::Baby { adult_at_tick: 100 }).unwrap();
        }
        let vertices = crate::entity_model::build_entity_model_vertices(
            &ecs, ticks, eye, &crate::override_registry::OverrideRegistry::new(),
            |_| (0.0, 1.0),
        );
        renderer.upload_entity_vertices(0, &vertices);
    }

    if show_hud {
        // Headless world captures normally need no UI icons. Register the
        // same atlas as the live HUD only when this preview draws the HUD.
        renderer.egui.upload_block_textures(&renderer.device, &renderer.queue, &textures, 16);
        let mut inventory = crate::inventory::Inventory::new();
        let mut pickaxe = crate::crafting::Tool::new(
            crate::crafting::ToolType::Pickaxe, crate::crafting::ToolMaterial::Iron,
        );
        pickaxe.durability = pickaxe.durability * 3 / 5;
        inventory.set_slot(0, Some(crate::item::ItemStack { item: crate::item::Item::Tool(pickaxe), count: 1 }));
        for (slot, block, count) in [
            (1, block::STONE, 64), (2, block::DIRT, 32),
            (3, block::OAK_PLANKS, 48), (4, block::TORCH, 24),
        ] {
            inventory.set_slot(slot, Some(crate::item::ItemStack::new_block(block, count)));
        }
        inventory.set_slot(5, Some(crate::item::ItemStack::new_material(crate::item::MaterialId::Bread, 12)));
        let viewport = crate::screen::ViewportRect { x: 0, y: 0, width, height };
        renderer.render_to_png_with_hud(output_path, |ctx, assets| {
            crate::hud_ui::draw_hud(
                ctx, &viewport, 0, &inventory, 0, crate::hud_ui::OffhandBox::Hidden, &registry, assets,
                13.0, 20.0, 11, 20, 6, false, false,
                eye, world_time, false, None, crate::hud_ui::PerfSamples::default(),
                crate::hud_ui::DebugReadout {
                    yaw: 0.0, biome: "Screenshot", light: None,
                    wind: crate::wind::WindSample::CALM,
                },
            );
        });
    } else {
        renderer.render_to_png(output_path);
    }
    log::info!("Done.");
}

/// L4 headless smoke for the third-person camera (Phase 1). Poses a player on
/// real terrain, sets the camera to over-the-shoulder, renders ONE frame to PNG,
/// and asserts the frame is non-blank AND the player's own avatar appears in the
/// lower-centre — the catastrophic-failure catch (black screen / avatar missing /
/// crash) plus a human-glanceable artifact. The avatar wears a solid magenta test
/// skin so the assertion can find it unambiguously against terrain/sky.
/// Spec: `docs/foundations/2026-06-09-third-person-camera.md`.
#[cfg(not(target_arch = "wasm32"))]
fn run_shot_3p(args: &[String]) {
    let default_path = "tools/smoke/out/play-3p.png".to_string();
    let output_path = args
        .iter()
        .position(|a| a == "--shot-3p")
        .and_then(|i| args.get(i + 1))
        .filter(|a| !a.starts_with("--"))
        .unwrap_or(&default_path)
        .clone();
    if let Some(dir) = std::path::Path::new(&output_path).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    log::info!("Axe'n'Stax -- Headless third-person (Phase 1) smoke → {output_path}");

    let registry = crate::block::BlockRegistry::new();
    let mut world = World::new();
    let biome_gen = crate::biome::BiomeGenerator::new(42, crate::biome::Generator::V2);
    let textures = crate::texture_gen::generate_textures();
    let mut renderer = pollster::block_on(Renderer::new_headless(1280, 720, &textures));

    let render_dist = 6;
    for dx in -render_dist..=render_dist {
        for dz in -render_dist..=render_dist {
            world.generate_column(dx, dz, &biome_gen);
            crate::lighting::run_initial_pass_for_column(&mut world, dx, dz, &registry);
        }
    }
    world.load_bundled_micro_models(&registry);
    for (cx, cy, cz) in world.chunk_positions().collect::<Vec<_>>() {
        let meshes = build_chunk_meshes(cx, cy, cz, &world, &registry);
        renderer.upload_chunk((cx, cy, cz), &meshes);
    }
    renderer.sync_micro_models(&world.micro_registry);

    // Stand the player on the terrain at the origin.
    let mut ground = 80;
    while ground > 0 && world.get_block(0, ground, 0) == block::AIR {
        ground -= 1;
    }
    let foot = glam::Vec3::new(0.5, ground as f32 + 1.0, 0.5);

    // Solid magenta test skin (layer 0) so the avatar is unmistakable in the PNG.
    let skin: Vec<u8> = std::iter::repeat_n([255u8, 0, 255, 255], 64 * 64).flatten().collect();
    renderer.write_avatar_skin(&skin);

    // The player faces -Z; build their own avatar (over-the-shoulder).
    let ps = crate::protocol::PlayerState {
        player_index: 0,
        x: foot.x,
        y: foot.y,
        z: foot.z,
        yaw: 0.0,
        pitch: 0.0,
        health: 20.0,
        held_kind: crate::protocol::item_kind::EMPTY,
        held_id: 0,
        anim_state: 0, // idle
        flags: 0,
        skin_key: 0,
        held_tool: crate::protocol::HeldWire::NO_TOOL, off_kind: 0, off_id: 0, off_tool: crate::protocol::HeldWire::NO_TOOL,
    };
    let eye = foot + glam::Vec3::new(0.0, 1.62, 0.0);

    // Re-open a rendered PNG and measure (distinct-colour count → non-blank;
    // magenta-ish pixels in the lower-centre → the self-avatar is on screen).
    fn assess(path: &str) -> (usize, u32) {
        let img = image::open(path).expect("re-open rendered PNG").to_rgba8();
        let (w, h) = img.dimensions();
        let mut seen: std::collections::HashSet<[u8; 3]> = std::collections::HashSet::new();
        for p in img.pixels() {
            seen.insert([p[0] >> 4, p[1] >> 4, p[2] >> 4]); // quantise to ignore dither
            if seen.len() > 12 {
                break;
            }
        }
        let (x0, x1) = ((w as f32 * 0.2) as u32, (w as f32 * 0.8) as u32);
        let (y0, y1) = ((h as f32 * 0.35) as u32, (h as f32 * 0.98) as u32);
        let mut magenta = 0u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let p = img.get_pixel(x, y).0;
                let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
                if r > 60 && b > 60 && g < 60 && (r - g) > 25 && (b - g) > 25 {
                    magenta += 1;
                }
            }
        }
        (seen.len(), magenta)
    }

    // Sibling paths next to the primary artifact (over-the-shoulder = the canonical
    // play-3p.png; first-person + orbit-behind alongside it for comparison).
    let parent = std::path::Path::new(&output_path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let sib = |name: &str| parent.join(name).to_string_lossy().into_owned();
    let first_path = sib("play-3p-first.png");
    let orbit_path = sib("play-3p-orbit.png");

    // Render one frame per camera mode. First-person draws NO self-avatar (the
    // viewmodel hand would, but it's off in headless) → expect ~0 magenta;
    // the two third-person modes draw the body → expect lots of magenta.
    let modes = [
        (crate::camera::CameraMode::FirstPerson, "first-person", first_path.as_str(), false),
        (crate::camera::CameraMode::OverShoulder, "over-the-shoulder", output_path.as_str(), true),
        (crate::camera::CameraMode::OrbitBehind, "orbit-behind", orbit_path.as_str(), true),
    ];
    let mut all_ok = true;
    let mut ps = ps;
    for (mode, label, path, expect_avatar) in modes {
        let mut camera = crate::camera::Camera::new(eye, 1280.0 / 720.0);
        camera.yaw = 0.0;
        camera.pitch = -0.18; // look slightly down so the body frames lower-centre
        camera.mode = mode;

        // Face the avatar where the camera looks (mirrors the game's self-avatar
        // path) so you see the back of the head — the 2026-06-09 facing fix.
        let fwd = camera.forward();
        ps.yaw = crate::entity_model::yaw_facing(fwd.x, fwd.z);

        let (skin_v, _held) = crate::entity_model::self_avatar_vertices(mode, &ps, 0.0, 0, 0, 1.0, &registry, crate::skin_uv::ArmModel::Classic, crate::armour_model::NO_ARMOUR, None);
        renderer.upload_avatar_vertices(0, &skin_v); // empty (first-person) clears the buffer

        renderer.update_camera(0, &CameraUniform::from_camera(&camera));
        renderer.render_to_png(path);

        let (colours, magenta) = assess(path);
        let non_blank = colours > 12;
        let avatar_ok = if expect_avatar { magenta > 200 } else { magenta < 50 };
        let ok = non_blank && avatar_ok;
        all_ok &= ok;
        log::info!(
            "{label:>17}: {} | non_blank={non_blank} ({colours} colours) avatar_px={magenta} (expect_avatar={expect_avatar}) → {}",
            path,
            if ok { "PASS" } else { "FAIL" }
        );
    }

    // ── Campaign N (2026-07-05) — night dimming smoke ────────────────────────
    // Same over-the-shoulder scene at midnight (sun.w ≈ 0.05): the self-avatar
    // carries its sampled sky (scaled by sun.w) in `sky_light` and its block
    // level in `tex_layer` bits 20..23, and the terrain/plants read
    // `sky * sun.w`, so the whole frame must go dark and the magenta body
    // must stop reading as bright magenta. Guards the entity/avatar/plant
    // night-light plumbing end-to-end (bake → attribute → shader).
    {
        let night_path = sib("play-3p-night.png");
        let mut camera = crate::camera::Camera::new(eye, 1280.0 / 720.0);
        camera.yaw = 0.0;
        camera.pitch = -0.18;
        camera.mode = crate::camera::CameraMode::OverShoulder;
        let fwd = camera.forward();
        ps.yaw = crate::entity_model::yaw_facing(fwd.x, fwd.z);

        let night_brightness = 0.05_f32;
        let (mut skin_v, _held) =
            crate::entity_model::self_avatar_vertices(camera.mode, &ps, 0.0, 0, 0, 1.0, &registry, crate::skin_uv::ArmModel::Classic, crate::armour_model::NO_ARMOUR, None);
        let ch = world.light_channels_at(foot.x, foot.y, foot.z);
        crate::entity_model::set_avatar_light(&mut skin_v, ch, night_brightness);
        renderer.upload_avatar_vertices(0, &skin_v);
        let mut cu = CameraUniform::from_camera(&camera);
        cu.sun_dir[3] = night_brightness;
        let day_sky = renderer.sky_color;
        let (r, g, b) = crate::camera::sky_color(night_brightness);
        renderer.sky_color = [r as f32, g as f32, b as f32];
        renderer.update_camera(0, &cu);
        renderer.render_to_png(&night_path);

        // Mean luminance of the day over-shoulder frame vs the night frame.
        let mean_luma = |path: &str| -> f32 {
            let img = image::open(path).expect("re-open rendered PNG").to_rgba8();
            let mut sum = 0.0_f64;
            let mut n = 0u64;
            for p in img.pixels() {
                sum += 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
                n += 1;
            }
            (sum / n as f64) as f32
        };
        let day_luma = mean_luma(&output_path);
        let night_luma = mean_luma(&night_path);
        let (_, night_magenta) = assess(&night_path);
        let dark_enough = night_luma < day_luma * 0.6;
        let avatar_dimmed = night_magenta < 50;
        let ok = dark_enough && avatar_dimmed;
        all_ok &= ok;
        log::info!(
            "       night-dim: {} | day_luma={day_luma:.1} night_luma={night_luma:.1} avatar_px={night_magenta} → {}",
            night_path,
            if ok { "PASS" } else { "FAIL" }
        );
        renderer.sky_color = day_sky;
    }

    // ── Phase 2 — no-snap collision smoke (orbit-behind, wall right behind) ──
    // Drop a STONE wall into the camera's pull-back path. It only needs to exist
    // in the world for the collision raycast (it ends up behind the clamped
    // camera, so no mesh upload is needed). Assert the camera CLAMPED (fraction <
    // 1) and that the frame still renders the avatar (proves the camera sat in
    // FRONT of the wall, not inside it — which would black out / occlude).
    {
        let walled_path = sib("play-3p-walled.png");
        let mut camera = crate::camera::Camera::new(eye, 1280.0 / 720.0);
        camera.yaw = 0.0;
        camera.pitch = -0.18;
        camera.mode = crate::camera::CameraMode::OrbitBehind;

        // Wall in the camera's pull-back path (orbit pulls toward +Z + up).
        let wz = eye.z.floor() as i32 + 2;
        let wy = eye.y.floor() as i32;
        for x in -1..=1 {
            for y in (wy - 1)..=(wy + 2) {
                world.set_block(x, y, wz, block::STONE);
            }
        }

        let frac = crate::raycast::camera_collision_fraction(&camera, &world, &registry);
        camera.collision_frac = frac;

        let fwd = camera.forward();
        ps.yaw = crate::entity_model::yaw_facing(fwd.x, fwd.z);
        // Opaque body (fade 1.0) — proves the camera clamped in front of the wall.
        let (skin_v, _held) =
            crate::entity_model::self_avatar_vertices(camera.mode, &ps, 0.0, 0, 0, 1.0, &registry, crate::skin_uv::ArmModel::Classic, crate::armour_model::NO_ARMOUR, None);
        renderer.upload_avatar_vertices(0, &skin_v);
        renderer.update_camera(0, &CameraUniform::from_camera(&camera));
        renderer.render_to_png(&walled_path);

        let (colours, magenta) = assess(&walled_path);
        let clamped = frac < 1.0; // the wall actually engaged the collision clamp
        let non_blank = colours > 12;
        let avatar_ok = magenta > 200; // body still framed → camera in front of the wall
        let ok = clamped && non_blank && avatar_ok;
        all_ok &= ok;
        log::info!(
            "    walled-orbit: {} | clamped={clamped} (frac={frac:.3}) non_blank={non_blank} ({colours} colours) avatar_px={magenta} → {}",
            walled_path,
            if ok { "PASS" } else { "FAIL" }
        );

        // ── Phase 3 — avatar fade-on-occlusion (same pulled-in scene) ────────
        // The camera is clamped close (frac<1) → the body would hide the aim, so
        // the self-avatar fades to a screen-door stipple. Render the SAME frame
        // with the computed fade and assert the avatar is partly see-through:
        // fewer body pixels than the opaque render, but still visible.
        let fade_path = sib("play-3p-fade.png");
        let fade = crate::camera::avatar_fade_alpha(frac);
        let (skin_fv, _h) =
            crate::entity_model::self_avatar_vertices(camera.mode, &ps, 0.0, 0, 0, fade, &registry, crate::skin_uv::ArmModel::Classic, crate::armour_model::NO_ARMOUR, None);
        renderer.upload_avatar_vertices(0, &skin_fv);
        renderer.update_camera(0, &CameraUniform::from_camera(&camera));
        renderer.render_to_png(&fade_path);

        let (fcolours, fmagenta) = assess(&fade_path);
        let faded = fade < 1.0; // the curve engaged a fade at this pull-in
        let thinned = fmagenta < magenta; // dither dropped some body pixels
        let still_visible = fmagenta > 200; // but the guy is still there
        let fok = faded && fcolours > 12 && thinned && still_visible;
        all_ok &= fok;
        log::info!(
            "     faded-orbit: {} | faded={faded} (alpha={fade:.3}) thinned={thinned} ({fmagenta} vs opaque {magenta}) still_visible={still_visible} → {}",
            fade_path,
            if fok { "PASS" } else { "FAIL" }
        );
    }

    if all_ok {
        log::info!("PASS — all camera modes rendered correctly (avatar shown only in third-person; no-snap collision clamps before a wall; fade thins the body when pulled in).");
    } else {
        log::error!("FAIL — see the per-mode lines above.");
        std::process::exit(1);
    }
}
