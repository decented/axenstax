//! Chunk streaming: incremental loading/unloading and initial bulk load.

use crate::chunk::CHUNK_SIZE;
use super::{MAX_CHUNK_Y, STREAM_BUDGET};

impl super::GameState {
    /// Generate and mesh chunks around all players (union of needed columns)
    /// and, on a world this host lends its server (D1), around every joiner's
    /// server body. First call does a bulk initial load; subsequent calls
    /// stream incrementally.
    pub(crate) fn stream_chunks(&mut self) {
        // Live render distance (Spec 39 — was the `RENDER_DISTANCE` const).
        let rd = self.effective_render_distance();

        // ── Part G: Union chunk streaming — needed columns across all players ──
        let player_cols: Vec<(i32, i32)> =
            self.players.iter().map(|slot| column_of(slot.player.pos)).collect();

        // Use player 0 for initial load centre
        let (pcx0, pcz0) = player_cols[0];

        if self.loaded_columns.is_empty() && !self.joined_push_only {
            // (A push-only joiner (B2a) holds only what its server has
            // pushed, so "nothing loaded" is not "never loaded" there.)
            // Fallback path only: the normal world entry runs through the
            // `GameMode::Loading` state, which drives `begin_load` + `step_load`
            // incrementally (and applies any spawn-pref override itself), so by
            // the time Playing calls this `loaded_columns` is already populated
            // and we skip to streaming below. This blocking `initial_load`
            // (= begin_load + drain) guards any path that reaches Playing with
            // no columns loaded.
            self.initial_load(pcx0, pcz0);
            // D3 — the completed local-world entry on this path too (a
            // refused load is already back in the lobby, and starts nothing).
            // A start that fails leaves for the lobby the way a refused load
            // does (`leave_world_with_notice`: no live world, no authority,
            // nothing queued); the frame then stops (`update_and_render`).
            if matches!(self.mode, crate::GameMode::Playing)
                && !self.loaded_columns.is_empty()
                && !self.enter_local_world()
            {
                debug_assert!(self.hosted_server.is_none() && self.live_world.is_none());
            }
            return;
        }

        // The streaming decision (which columns to load this frame, nearest
        // player 0 first, and which to unload) is the pure
        // `plan_stream_step_for`, shared with the dedicated server's streamer
        // (`server_stream.rs`). SELF-HEAL: a column that's marked loaded but
        // has no bedrock floor (a "void column", the floor-grid-holes bug) is
        // re-queued too — see `is_void_column`.
        //
        // D1 review fix 1 — on a world this host lends its server, every
        // joiner's server body anchors the streamer too, at the server's sim
        // distance (`client_stream_anchors`): this world is the only one the
        // server simulates them on, so the host walking off must not unload
        // the ground under them. A joiner's own column orders like player 0's,
        // so it is never stuck behind the host's far ring. Every streamed
        // column is meshed, joiner-only ones too: a column already marked
        // loaded is never meshed later, so skipping would leave holes when the
        // host walks over (the far-joiner meshing cost is a known follow-up).
        let joiner_cols = self
            .hosted_server
            .as_ref()
            .map(|hs| hs.lent_joiner_columns())
            .unwrap_or_default();
        // A dead joiner's spawn column, and the world spawn's (its fallback).
        let respawn_cols = respawn_anchor_columns(
            self.hosted_server
                .as_ref()
                .map(|hs| hs.lent_respawn_columns(&self.world))
                .unwrap_or_default(),
            world_spawn_chunk(&self.world, &self.biome_gen),
        );
        let anchors = client_stream_anchors(&player_cols, rd, !self.joined(), &joiner_cols, &respawn_cols);
        let mut nearest_to = vec![(pcx0, pcz0)];
        nearest_to.extend_from_slice(&joiner_cols);
        nearest_to.extend_from_slice(&respawn_cols);
        let world = &self.world;
        let intake = &self.chunk_intake;
        // A column the server pushed (B2a) is never "void" here: it is the
        // server's, exactly as it is, and never regenerated.
        // Planned unbounded, then filtered, then cut to the budget: a column
        // that must wait never takes a frame's load slot from one that can go.
        let mut step = plan_stream_step_for(
            &anchors,
            &nearest_to,
            usize::MAX,
            &self.loaded_columns,
            |cx, cz| !intake.holds_pushed((cx, cz)) && is_void_column(world, cx, cz),
        );
        // B2a — never generate a column part-way through its push (the rest
        // of it is on the way), and a push-only joiner (another terrain
        // generator than the host's) generates nothing at all. B2b fix D1 —
        // a column the server has yet to decide IS generated, as a
        // single-player client would: a note confirms it, a push replaces it
        // whole (so a touched column may show pristine terrain until then).
        if self.joined_push_only {
            step.load.clear();
        } else {
            step.load.retain(|&col| !intake.holds_pushed(col));
            step.load.truncate(STREAM_BUDGET);
        }
        // B2a — a part-pushed column (never counted loaded) that has left
        // every anchor's range is let go like a loaded one, so no stray half
        // column outlives the push that started it.
        let mut stray =
            columns_outside_anchors(&intake.part_pushed_columns(&self.loaded_columns), &anchors, UNLOAD_HYSTERESIS);
        // B2b — likewise a column noted local whose turn to be generated
        // never came before this client moved away.
        stray.extend(columns_outside_anchors(
            &intake.local_not_loaded(&self.loaded_columns),
            &anchors,
            UNLOAD_HYSTERESIS,
        ));
        // B2a verify NEW-1 — never let go of what the server keeps sending:
        // its push radius follows the SERVER body, which a ride leaves
        // behind (`ChunkIntake::keeps_near_server_body`).
        stray.retain(|&col| !intake.keeps_near_server_body(col, rd));
        step.unload.retain(|&col| !intake.keeps_near_server_body(col, rd));
        for col in stray {
            self.chunk_intake.let_go(&mut self.world, col);
            self.drop_column_meshes(col);
        }
        if step.healed > 0 {
            log::warn!(
                "stream_chunks self-heal: re-generating {} void column(s) \
                 (marked loaded but unfloored) near player 0",
                step.healed
            );
        }

        for &(cx, cz) in &step.load {
            // Spec 02 §7.5 — an evicted (edited / saved) column comes back
            // from the store; only a never-kept column is (re)generated. This
            // also covers the void self-heal: it never regenerates over an
            // evicted column. The rest mirrors the save-load path (light,
            // fluid/fire rescan; the meshes follow for the whole batch).
            self.column_sims().stream_in(cx, cz);
            // B2b — a column noted local has its check queued.
            self.chunk_intake.column_held((cx, cz));
        }
        // Mesh the whole batch once: each section built at most once, all-air
        // sections skipped, the neighbours' seams and any over-budget section
        // left to the dirty-mesh queue (`stream_mesh`).
        self.mesh_stream_batch(&step.load, crate::stream_mesh::MeshPolicy::STREAMING);

        // Unload columns that are outside ALL anchors' radius (+
        // `UNLOAD_HYSTERESIS`) — the players' render distance, and a lent
        // world's joiners' sim distance. Planned before the loads above, which
        // are all inside an anchor's radius, so never in this set.
        for &(cx, cz) in &step.unload {
            // Reclaims the column's scattered wildlife and evicts / drops its
            // blocks (Spec 02 §7.5) — see `ColumnSims::stream_out`.
            self.column_sims().stream_out(cx, cz);
            // B2a — a column the server pushed (or, B2b, said is local) is
            // discarded, never kept evicted, and the server told: it pushes
            // or decides it afresh on return. One this client generated
            // before any verdict is not the server's: `stream_out` kept or
            // dropped it like a single-player column, and nothing is told.
            self.chunk_intake.let_go(&mut self.world, (cx, cz));
            self.drop_column_meshes((cx, cz));
        }
    }

    /// Phase B2b — check column `col` against its "local" note now, whatever
    /// the frame's budget, if this client holds it (loaded) and its check is
    /// pending (`ChunkIntake::verify_local`): a server change is about to land
    /// on it. A column the check let go of is unloaded
    /// ([`Self::unload_let_go_column`]). Returns what the check cost in
    /// column hashes (`ColumnCheck::cost`), `0` if it ran none.
    fn check_column_now(&mut self, col: (i32, i32)) -> usize {
        if !self.loaded_columns.contains(&col) {
            return 0;
        }
        let check = self.chunk_intake.verify_local(&mut self.world, &self.biome_gen, col);
        if check.let_go() {
            self.unload_let_go_column(col);
        }
        check.cost()
    }

    /// Phase B2b — a column the check let go of (a real generation
    /// difference: discarded and reported, the push-everything switch set)
    /// is unloaded with it: wildlife, fluids and loaded mark, then meshes.
    fn unload_let_go_column(&mut self, col: (i32, i32)) {
        self.column_sims().stream_out(col.0, col.1);
        self.drop_column_meshes(col);
    }

    /// The world-side state a column stream-in / stream-out touches, borrowed
    /// from this client (see [`ColumnSims`]).
    fn column_sims(&mut self) -> ColumnSims<'_> {
        ColumnSims {
            world: &mut self.world,
            loaded: &mut self.loaded_columns,
            registry: &self.registry,
            biome_gen: &self.biome_gen,
            water: &mut self.water,
            lava: &mut self.lava,
            fire: &mut self.fire,
            ecs: &mut self.ecs,
            tick: self.tick_counter,
        }
    }

    /// Blocking world load — `begin_load` then drain the whole queue. Kept as
    /// the `stream_chunks` fallback; the live path drives `begin_load` +
    /// `step_load` incrementally from the `GameMode::Loading` state. Params are
    /// unused (the load centre is derived from the restored/placed player);
    /// retained so the call-site signature is unchanged.
    pub(crate) fn initial_load(&mut self, _pcx: i32, _pcz: i32) {
        if !self.begin_load() {
            return; // refused: back in the lobby with the notice
        }
        while !self.load_queue.is_empty() {
            self.step_load(usize::MAX);
        }
    }

    /// One-shot world-load setup: read the save (or mark fresh), restore players,
    /// place the spawn, apply any spawn-pref override, rebuild overrides, then
    /// build `load_queue` (every column within render distance ∪ saved columns,
    /// nearest-first). The heavy per-column gen+light+mesh is drained by
    /// `step_load`, so the loading screen animates instead of freezing.
    ///
    /// Returns `false` when the world is on disk but failed to load: it is NOT
    /// replaced by a fresh world — the player is back in the lobby with "This
    /// world couldn't be opened: <why>. Nothing was changed.", the world was never
    /// marked live, and nothing was written (Spec 02 §8.4, `world_open`).
    pub(crate) fn begin_load(&mut self) -> bool {
        // Direct loads also need the device's mesh settings before the first batch.
        self.sync_mesh_settings();
        // Owner-inbox #18 — upload one shared baked shell per registered
        // micro-model type before chunks stream in (idempotent + cheap; empty
        // until a block is bound in Phase C). Per-chunk instance buffers are then
        // populated by `upload_chunk`.
        self.renderer.sync_micro_models(&self.world.micro_registry);
        // Spec 40 persistence — restore the player's global wardrobe on world enter.
        // Native loads synchronously here; WASM kicks off the async Stash load (drained
        // by the main loop). `wardrobe_remember` gates whether the personal layer is
        // applied (read before the reapply that `seed`-equivalent code triggers).
        self.wardrobe_remember = crate::wardrobe_store::load_remember();
        self.wardrobe_user_acted = false;
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(set) = crate::wardrobe_store::load() {
                let base = crate::texture_gen::texture_count();
                self.world.player_wardrobe =
                    crate::override_registry::OverrideRegistry::from_set(set, base);
            }
        }
        #[cfg(target_arch = "wasm32")]
        self.kick_off_wardrobe_load();
        // A new world starts from the player's own quality values: an auto-quality
        // offset left over from the last world must not shrink this load.
        self.governor.reset();
        self.governor.rebase(&self.graphics);
        // Live render distance (Spec 39 — was the `RENDER_DISTANCE` const).
        let rd = self.effective_render_distance();
        // One-shot resume intent from the WASM poll branch (see the field doc
        // on `GameState.world_preloaded`) — consumed here so it can never leak
        // into a later world entry.
        let world_preloaded = std::mem::take(&mut self.world_preloaded);
        let crossing_requested = crate::millrace::take_request(&mut self.pending_spawn_pref);
        // Try loading a saved world first (the autosave first, for crash
        // recovery, falling back to the last manual save if it fails).
        // A joined session never reads a local save: an old "remote_game"
        // folder (written by builds before 2026-09-28) would otherwise restore
        // another server's inventory, position and chunks into this one.
        #[cfg(not(target_arch = "wasm32"))]
        let mut selected_personal_directory = crate::save::world_dir(&self.world_name);
        // S11b (S12a-09) — the way home's reopen must find its save: taken at every load, so it never reaches a
        // later one.
        #[cfg(not(target_arch = "wasm32"))]
        let way_home = self.way_home_load.take().filter(|w| w.home == self.world_name);
        #[cfg(not(target_arch = "wasm32"))]
        let must_exist = way_home.is_some();
        // One process at a time has a world open: held from here until `leave_world`. A joined
        // session opens none.
        #[cfg(not(target_arch = "wasm32"))]
        {
            // Every way out of a world has waited for its last autosave already.
            self.finish_background_save();
            self.world_session = Default::default();
            if self.persists_locally() {
                match crate::world_session::open(&crate::save::world_dir(&self.world_name)) {
                    Ok(session) => self.world_session = session,
                    Err(why) => {
                        log::warn!("world '{}' is open in another process", self.world_name);
                        self.leave_world_with_notice(crate::world_exit::SaveChoice::Abandon, why);
                        return false;
                    }
                }
            }
        }
        // Opened from `world.dat`: an older autosave beside it is cleared only once this
        // entry's own writes have landed (below), so an entry refused before then keeps it.
        #[cfg(not(target_arch = "wasm32"))]
        let mut opened_last_save = false;
        let mut load_result = if !self.persists_locally() {
            None
        } else {
            match crate::world_open::open_world(
                &self.world_name,
                &mut self.world,
                crate::world_open::AutosavePolicy::PreferKeepStale,
            ) {
                // The world the way home queued went after its check (S12a-09): nothing is made, nothing is
                // written, and the lobby says where the world would be.
                #[cfg(not(target_arch = "wasm32"))]
                Ok(crate::world_open::OpenedWorld::New) if must_exist => {
                    log::warn!("world '{}' went before the way home could reopen it", self.world_name);
                    self.leave_world_with_notice(
                        crate::world_exit::SaveChoice::Abandon,
                        crate::gate_travel::IN_YOUR_LIST.to_string(),
                    );
                    return false;
                }
                Ok(crate::world_open::OpenedWorld::New) => None,
                Ok(crate::world_open::OpenedWorld::Loaded { save, chunks, from }) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    if from.opened_from_autosave() { selected_personal_directory = selected_personal_directory.join("autosave"); }
                    #[cfg(not(target_arch = "wasm32"))]
                    { opened_last_save = from == crate::world_open::OpenedFrom::LastSave; }
                    // An autosave the world opened from is KEPT until a save lands
                    // (`world_exit::should_clear_autosave`, `pause_save`): with a
                    // damaged world.dat it is the only good copy, and deleting it
                    // here lost the world to a crash before the next save
                    // (review 2026-10-06). The next autosave overwrites it anyway.
                    // Until a save lands, "Quit without saving" keeps it too
                    // (`world_exit::SessionSaves`).
                    self.session_saves =
                        crate::world_exit::SessionSaves::opened(from.opened_from_autosave());
                    if let Some(note) = from.player_note() {
                        self.toast = Some((
                            note,
                            web_time::Instant::now() + std::time::Duration::from_secs(10),
                        ));
                    }
                    Some((*save, chunks))
                }
                Err(why) => {
                    // Never a fresh world over a world that is there but failed
                    // to load: nothing is generated, the world is never marked
                    // live, nothing is written.
                    log::error!("world '{}' refused: {why}", self.world_name);
                    self.leave_world_with_notice(
                        crate::world_exit::SaveChoice::Abandon,
                        crate::save_format::unopenable_message(&why),
                    );
                    return false;
                }
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let personal = if self.persists_locally() {
            let selected = (|| -> Result<Option<crate::joiner_save::JoinerSave>, String> {
                let directory = crate::save::world_dir(&self.world_name);
                let Some(proof) = crate::handover::live::personal_adapter::proof(&directory)? else {
                    if let Some(snapshot) = load_result.as_ref().and_then(|(save, _)| save.local_personal.as_ref()) {
                        let selected_scope = load_result.as_ref().and_then(|(save, _)| save.quest_world.as_ref()).map(|world| world.scope);
                        let saved = crate::gameplay_attachment::selected_world_local(snapshot, selected_scope, self.handover_signed_in(), Some(0))?;
                        crate::handover::live::personal_adapter::confirm_durable(&selected_personal_directory.join("world.dat"))?;
                        return Ok(Some(saved));
                    }
                    if crate::handover::live::personal_adapter::has_bound_records(&directory)? {
                        return Err("This world's saved player authority is missing. Nothing was reset.".into());
                    }
                    let scope = load_result.as_ref().and_then(|(save, _)| save.quest_world.as_ref()).map(|world| world.scope);
                    if let Some(saved) = crate::gameplay_attachment::returned_world_local(&directory, scope, self.handover_signed_in())? {
                        let snapshot = &mut load_result.as_mut().ok_or("saved player has no selected world snapshot")?.0;
                        snapshot.local_personal = Some(crate::personal_value::LocalPersonalSave(saved.encode()?));
                        crate::handover::live::personal_adapter::write_world_snapshot(&directory, &selected_personal_directory, snapshot)?;
                        return Ok(Some(saved));
                    }
                    return Ok(None);
                };
                let key = self.handover_signed_in().ok_or("Sign in as this world's saved host before opening it.")?;
                if key != proof.local_owner() { return Err("Sign in as this world's saved host before opening it.".into()); }
                proof.confirm_authority_durable(&directory)?;
                // A snapshot that already carries the player wins (and repairs the sidecar);
                // otherwise the initial selected snapshot is established before first play:
                // explicit discard must have a personal baseline to restore.
                let snapshot = load_result.as_mut().map(|(save, _)| save);
                crate::handover::live::personal_adapter::select_on_open(&directory, &selected_personal_directory, key, &proof, snapshot).map(Some)
            })();
            match selected {
                Ok(value) => value,
                Err(why) => { self.leave_world_with_notice(crate::world_exit::SaveChoice::Abandon, format!("This world couldn't be opened: {why}")); return false; }
            }
        } else { None };
        // The selected-player writes landed (or there were none): a stale autosave goes now.
        #[cfg(not(target_arch = "wasm32"))]
        if opened_last_save {
            crate::world_open::clear_stale_autosave(&self.world_name);
        }
        #[cfg(not(target_arch = "wasm32"))]
        { self.local_personal = None; }
        // A world that opened (or is genuinely new) gets its Proof-of-Play secret
        // persisted now — deferred from the lobby so a refused world is never
        // written (`GameState::apply_world_seed`) — or, when the open had to
        // rebuild a torn meta, the session adopts the secret it persisted.
        #[cfg(not(target_arch = "wasm32"))]
        if self.persists_locally() {
            self.persist_pop_secret_if_missing();
        }

        // Save path = resuming an existing world; the `else if` below is a
        // fresh world (no save / load failed AND nothing preloaded), which is
        // where the one-time kits + spawn placement live so they never re-apply
        // on re-entry (2026-06-16 playtest: the tester said "loads of blocks you
        // havnt gotten" + "spawn in flying" on every join). A WASM resume takes
        // NEITHER branch: the sync load always fails there, but the game_loop
        // poll branch already restored world + players (`world_preloaded`), so
        // running FRESH would clobber the restored position + kit slots.
        let load_ok = load_result.is_some();
        // A brand-new world of this machine's own (not a resume, not a joined
        // session): its start is its respawn point, whatever spawn preference
        // then moves it (`start_at`, and again after that move below).
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut fresh = fresh_setup_wanted(load_ok, world_preloaded) && !self.joined();
        if let Some((save_data, _chunk_count)) = load_result {
            // Before the load queue stamps anything with the tick (fires).
            self.restore_saved_clock(save_data.clock());
            // Build per-player restore list: new saves have a `players` Vec;
            // old saves have an empty Vec — fall back to legacy single-player fields.
            let player_saves: Vec<crate::save::PlayerSaveData> = if save_data.players.is_empty() {
                vec![crate::save::PlayerSaveData {
                    x: save_data.player_x,
                    y: save_data.player_y,
                    z: save_data.player_z,
                    yaw: 0.0,
                    pitch: 0.0,
                    health: save_data.player_health,
                    hotbar_slot: save_data.hotbar_slot,
                    inventory: save_data.inventory.clone(),
                    // Legacy single-player save: no spawn_pos field.
                    // Loader falls back to last position.
                    spawn_pos: None,
                    hunger: 20,
                    reputation: vec![],
                    tamed_pets: vec![],
                    armour_slots: [None, None, None, None],
                    kill_counter: vec![],
                    bounties_claimed: vec![],
                }]
            } else {
                // Never more seats than a computer has, whatever the file lists (the 2026-12 security review, B3).
                save_data.players.iter().take(crate::save::MAX_SAVED_PLAYERS).cloned().collect()
            };

            let meta = crate::save::load_world_meta(&self.world_name);
            self.set_play_mode(crate::play_mode::PlayMode::from_meta_str(&meta.game_mode));
            self.is_commands_enabled = meta.commands_enabled;
            self.explosives_enabled = meta.explosives_enabled;
            self.fire_spread_enabled = meta.fire_spread_enabled;
            self.difficulty = meta.difficulty.clone();

            // Pre-allocate slots + GPU resources for every saved player before the
            // restore loop runs. Previously get_mut(i) silently returned None for
            // indices beyond the initial single PlayerSlot, so a 2-player save
            // would drop Player 2 on load. Cross-platform: WASM now supports
            // up to 4 local players via the web Gamepad backend (spec 15).
            {
                while self.players.len() < player_saves.len() {
                    let idx = self.players.len();
                    let p_save = &player_saves[idx];
                    let spawn = glam::Vec3::new(p_save.x, p_save.y, p_save.z);
                    let slot = crate::player_slot::PlayerSlot::new(idx, spawn, 0.5);
                    self.players.push(slot);

                    let gpu = self.renderer.create_player_resources();
                    self.renderer.player_gpu.push(gpu);
                }

                if self.players.len() > 1 {
                    self.screens = crate::screen::compute_screen_layout(
                        self.players.len(),
                        self.renderer.width,
                        self.renderer.height,
                    );
                    for screen in &self.screens {
                        let pidx = match &screen.content {
                            crate::screen::ScreenContent::LocalPlayer(sidx) => *sidx,
                        };
                        if let Some(p) = self.players.get_mut(pidx) {
                            p.camera.aspect = screen.viewport.aspect();
                        }
                    }
                }
            }

            // Restore each player from save
            for (i, p_save) in player_saves.iter().enumerate() {
                if let Some(slot) = self.players.get_mut(i) {
                    slot.player.pos = glam::Vec3::new(p_save.x, p_save.y, p_save.z);
                    slot.player.velocity = glam::Vec3::ZERO;
                    slot.player.reset_fall();
                    slot.let_go_grapple(); // Tier 3 S8g: this lets go of a grapple rope (and drops a pending press).
                    slot.camera.yaw = p_save.yaw;
                    slot.camera.pitch = p_save.pitch;
                    slot.combat.health = p_save.health;
                    slot.combat.hunger = p_save.hunger;
                    slot.hotbar_slot = p_save.hotbar_slot;
                    // Resume grounded — never auto-fly on load. Creative can still
                    // double-tap space to fly; flight capability is gated by the
                    // play mode in `Player::tick`, not by this initial state
                    // (2026-06-16 playtest: the tester said "spawn in flying… you dont
                    // want that"). Survival/Adventure were already grounded.
                    slot.player.flying = false;
                    crate::save::restore_inventory(&mut slot.inventory, &p_save.inventory);
                    slot.armour_slots = crate::save::restore_armour_slots(&p_save.armour_slots);
                    // The off-hand rides the appended field 63; an older save
                    // has none, so it loads empty.
                    slot.offhand = crate::save::restore_offhand(save_data.player_offhands.as_ref(), i);
                    // Spec 19 — reputation rebuild from the flattened save
                    // Vec. Legacy saves arrive with an empty Vec so the
                    // restore is a no-op (rep starts at Neutral with every
                    // village), preserving the prior load behaviour.
                    slot.reputation = crate::reputation::Reputation::default();
                    for &(vid, score) in &p_save.reputation {
                        slot.reputation.per_village.insert(vid, score);
                    }
                    // Spec 33 — restore kill_counter + bounties_claimed.
                    // Legacy saves arrive empty via #[serde(default)].
                    // kill_counter persistence means a player who killed
                    // 9 zombies and quits resumes at 9, not 0.
                    slot.kill_counter.clear();
                    for &(kind, n) in &p_save.kill_counter {
                        slot.kill_counter.insert(kind, n);
                    }
                    slot.bounties_claimed.clear();
                    for &(id, n) in &p_save.bounties_claimed {
                        slot.bounties_claimed.insert(id, n);
                    }
                    // Wave 20: bed-set spawn-point persistence. New saves
                    // carry it; legacy saves (None) fall back to the
                    // player's last position so they respawn near where
                    // they quit, not at world spawn.
                    slot.spawn_pos = match p_save.spawn_pos {
                        Some([sx, sy, sz]) => glam::Vec3::new(sx, sy, sz),
                        None => slot.player.pos,
                    };
                }
            }

            // Wave 3 (#45 P3) — restore player 0's locked inventory slots
            // (top-level field; split-screen players' locks aren't persisted yet).
            if let Some(p0) = self.players.get_mut(0) {
                p0.inventory.set_locked_from(&save_data.locked_slots);
            }

            // Mark loaded columns from existing chunks
            mark_held_columns_loaded(&self.world, &mut self.loaded_columns);

            // Rail freight Phase 1 (Task 1.6) — re-spawn persisted carts into
            // the SAME ECS this client ticks (`cart::tick_carts` reads
            // `self.ecs`), so a saved in-flight cart resumes rolling on reload.
            // Carts are ECS entities, not block-entities, so they aren't part of
            // `apply_world_save_state` (which only touches the voxel `World`) —
            // they need the ECS handle, which is in scope here. Old saves have an
            // empty `carts` Vec via `#[serde(default)]`, so this is a no-op for
            // pre-rail worlds.
            for s in &save_data.carts {
                crate::cart::spawn_cart_from(&mut self.ecs, s.data.clone());
            }

            // Animals Wave 2 — re-spawn persisted TAMED pets (wolves,
            // nostriches) into this client's ECS, carrying their saved owner +
            // AI/tame state. NOT tagged `Scattered`, so they survive chunk
            // unload like a villager/golem would. Old saves have an empty
            // `saved_mobs` Vec via `#[serde(default)]`, so this is a no-op for
            // pre-Wave-2 worlds. (Untamed wildlife isn't persisted — it
            // re-scatters deterministically.)
            if let Err(error) = crate::steed_save::restore_pets(&mut self.ecs, &save_data.saved_mobs, true) {
                self.leave_world_with_notice(crate::world_exit::SaveChoice::Abandon, format!("This world's saved creatures couldn't be restored: {error}"));
                return false;
            }

            if let Some(saved) = &save_data.quest_world
                && let Err(error) = crate::quest_npcs::restore(&mut self.ecs, saved)
            {
                self.leave_world_with_notice(crate::world_exit::SaveChoice::Abandon, format!("This world's quest givers couldn't be restored: {error}"));
                return false;
            }
            // Ordinary villagers are not saved but the village marks are: drop the
            // marks of villages nobody restored into, so the village sweep
            // repopulates them (Spec 05 §3.13).
            crate::village_gen::forget_unattended_villages(&mut self.world, &self.ecs);

            // Heavy per-column work (lighting, water, gen-missing, meshing, mob
            // scatter) is deferred to `step_load`, driven by the queue built at
            // the end of `begin_load`. Spec 30: light isn't persisted, so the
            // queue re-runs the light pass per column before meshing it.
            log::info!(
                "Restored saved world '{}' ({} entities). Queuing chunk build.",
                self.world_name,
                self.ecs.len(),
            );
        } else if fresh_setup_wanted(load_ok, world_preloaded) {
            // ── Fresh world: nothing saved here yet, or a joined session. A world
            // that is saved here but failed to load never reaches this branch
            // (refused above). ──
            // Generate the small spawn-placement area (3×3 columns around the
            // world spawn column, covering find_surface_spawn's block-radius-6
            // spiral) so the player
            // can be placed on real ground. Lighting too, so the first mesh built
            // for these columns isn't dark. The rest of the render distance is
            // generated + meshed by `step_load` from the queue.
            // (A push-only joiner (B2a) generates nothing: its spawn is the
            // host's, and its ground is what the host pushes.)
            // On a later generator the spawn is a dry column searched outward
            // from the origin, so the 3×3 is round that column.
            let pregen: Vec<(i32, i32)> = if self.joined_push_only {
                Vec::new()
            } else {
                spawn_pregen_columns(&self.world, &self.biome_gen).to_vec()
            };
            let crossing = crossing_requested && fresh && matches!(self.play_mode, crate::play_mode::PlayMode::Survival);
            for &(dx, dz) in &pregen {
                self.world.generate_column(dx, dz, &self.biome_gen);
                if !crossing {
                    crate::lighting::run_initial_pass_for_column(&mut self.world, dx, dz, &self.registry);
                }
                self.loaded_columns.insert((dx, dz));
                self.chunk_intake.column_held((dx, dz));
            }
            if crossing {
                // Light this site only once its roofs are in. Lighting the empty air first leaves
                // full sky under the eaves. Step-load registers the pool and spring as usual.
                if crate::millrace::install(&mut self.world, &mut self.ecs, &self.biome_gen) {
                    self.players[0].camera.pitch = -0.23;
                } else {
                    log::warn!("Millrace Crossing site unavailable. Keeping the original landscape.");
                }
                for (dx, dz) in pregen {
                    crate::lighting::run_initial_pass_for_column(&mut self.world, dx, dz, &self.registry);
                }
            }

            // Place the player on solid ground — never on tree canopy (#9) or in
            // water. Flat/Workshop worlds use the known fixed floor (avoids the
            // biome-height scan starting below y=79 and missing the flat floor).
            // The start is also the respawn point: a new world used to leave
            // `spawn_pos` at the fresh-slot default over the origin, so a death
            // with no bed dropped the player there, often into the sea.
            let spawn = world_spawn_point(&self.world, &self.biome_gen);
            self.players[0].start_at(spawn);
            log::info!("Fresh world spawn at {spawn}.");

            // New creative world starts with an EMPTY hotbar (owner 2026-07-02).
            // A creative builder picks their own blocks from the B search /
            // inventory, and the 36-slot inventory (hotbar included) persists
            // across save/load — so no starter kit is dumped on a fresh world.
            // The Workshop is the one exception: it needs its Bellows tool to
            // function, so it still receives that (brand-new world only — this
            // branch is never reached on re-entry, so it's never re-dumped).
            if !self.joined() {
                crate::starter_kit::grant_fresh_kit(&mut self.players[0].inventory,
                    &self.world.world_type, self.is_creative, self.world.is_workshop);
            }

            // Phase 6 — start every player in the remembered camera perspective.
            let default_mode = self.graphics.default_camera_mode;
            for slot in &mut self.players {
                slot.camera.mode = default_mode;
            }
        } else {
            // WASM preloaded resume: world + players were already restored by
            // the game_loop poll branch before `GameMode::Loading` was entered
            // — nothing to place, nothing to dump. The common tail below builds
            // the chunk queue around the RESTORED player position.
            log::info!(
                "Resuming preloaded world '{}' — skipping fresh-world setup.",
                self.world_name
            );
            // Every column the unpacked record holds is queued and loaded as
            // it is, as the folder load above does: one outside the first
            // load circle was otherwise generated over when it streamed in.
            mark_held_columns_loaded(&self.world, &mut self.loaded_columns);
        }

        #[cfg(not(target_arch = "wasm32"))]
        if let Some(save) = personal {
            match crate::handover::live::personal_adapter::install(&save, &mut self.players[0]) {
                Ok(binding) => {
                    self.local_personal = Some(binding);
                    // A personal save has set this slot's position and spawn.
                    fresh = false;
                    self.players[0].gameplay_clock.restore(self.tick_counter);
                },
                Err(why) => { self.leave_world_with_notice(crate::world_exit::SaveChoice::Abandon, format!("This world couldn't be opened: {why}")); return false; }
            }
        }

        // ── Common tail (all paths) ─────────────────────────────────────────
        // Rebuild the derived render registry (official + wardrobe + override).
        self.reapply_overrides();

        // A saved respawn point that is the legacy default was never chosen:
        // it is the world spawn (`spawn_safety::restored_spawn`).
        self.repair_legacy_spawns();

        let cs = CHUNK_SIZE as i32;
        // A joined session starts where the HOST placed us (JoinAccept spawn,
        // T2-9), not at this machine's own fresh-world spawn search.
        if let Some(spawn) = self.pending_join_spawn.take() {
            log::info!("Joined-world spawn from the host at {spawn:?}");
            // B2a — the loading screen holds until the server has pushed the
            // ground round the spawn (`step_or_begin_load`).
            self.join_ring_wait =
                Some((column_of(spawn), web_time::Instant::now() + JOIN_RING_WAIT_LIMIT));
            self.place_player0_and_pregen(spawn);
            // The server's body starts exactly there (Spec 04 §5.3): no local
            // spawn preference may move ours away from it.
            self.pending_spawn_pref = crate::spawn_pref::SpawnPref::Default;
        }

        // Apply a pending spawn-pref override (moved here from `stream_chunks`):
        // resolve the requested spawn, move the player, and pre-generate a small
        // area so they don't drop into void before the queue fills the rest in.
        if !matches!(self.pending_spawn_pref, crate::spawn_pref::SpawnPref::Default) {
            let saved = self.players[0].player.pos;
            let new_pos = crate::spawn_pref::resolve_spawn(
                self.pending_spawn_pref,
                self.biome_gen.seed,
                &self.biome_gen,
                saved,
            );
            if new_pos != saved {
                log::info!(
                    "Spawn override ({:?}): teleporting from {:?} to {:?}",
                    self.pending_spawn_pref, saved, new_pos,
                );
                self.place_player0_and_pregen(new_pos);
                // The resolved y is an estimate from the 2D height; on a v3
                // world the real top can be ~20 blocks off (inside rock, or a
                // drop). The columns round it are generated now, so stand on
                // real ground with headroom (a v2 world is left as resolved).
                if !self.joined_push_only {
                    let snapped = snap_spawn_to_ground(&self.world, &self.biome_gen, new_pos);
                    if snapped != new_pos {
                        log::info!("Spawn override snapped onto ground: {new_pos:?} -> {snapped:?}");
                        self.players[0].player.pos = snapped;
                    }
                }
            }
            self.pending_spawn_pref = crate::spawn_pref::SpawnPref::Default;
        }
        // Tier 3 S12c (spec B §5.3) — a world reopened by the way home: the rider comes out of the arch
        // that names the far host, in a cart (`gate_travel_game`).
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(way_home) = way_home {
            self.arrive_home_by_line(way_home);
        }
        // The start the player was finally given (a "Near village" or biome
        // preference moves it off the world spawn `start_at` recorded) is the
        // respawn point, so a first death does not send them back to a world
        // spawn that may be hundreds of blocks away. Loads and joins are not
        // `fresh`: their saved or host-given spawn stands.
        if fresh {
            self.players[0].spawn_pos = self.players[0].player.pos;
        }

        // Build the load queue: every column within render distance around the
        // final player position ∪ all already-loaded (saved) columns, nearest
        // first. `step_load` drains it.
        let fpx = (self.players[0].player.pos.x.floor() as i32).div_euclid(cs);
        let fpz = (self.players[0].player.pos.z.floor() as i32).div_euclid(cs);
        // A client on its own world loads the same circle `stream_chunks` keeps
        // (Perf B2); a joiner's ground is the server's square.
        let mut cols = load_queue_order(&self.loaded_columns, (fpx, fpz), rd, !self.joined());
        // A push-only joiner (B2a) builds nothing itself: its loading screen
        // waits for the pushed spawn ring instead (`join_ring_pending`).
        if self.joined_push_only {
            cols.clear();
        }
        self.load_queue = cols.into();
        true
    }

    /// [`repair_legacy_spawn_slots`] on this session's world and local slots.
    /// A joined client's spawn point is the server's: nothing to repair.
    fn repair_legacy_spawns(&mut self) {
        if self.joined() || self.joined_push_only {
            return;
        }
        repair_legacy_spawn_slots(
            &mut self.world,
            &self.biome_gen,
            &self.registry,
            &mut self.loaded_columns,
            &mut self.chunk_intake,
            &mut self.players,
        );
    }

    /// Move player 0 to `pos` (at rest) and pre-generate + light the 5×5
    /// columns around it, so they don't drop into void before the load queue
    /// fills the rest in. Shared by the joined-world spawn and the spawn-pref
    /// override in `begin_load`. A push-only joiner (B2a) only moves: its
    /// ground is what the server pushes.
    pub(crate) fn place_player0_and_pregen(&mut self, pos: glam::Vec3) {
        let cs = CHUNK_SIZE as i32;
        self.players[0].player.pos = pos;
        self.players[0].player.velocity = glam::Vec3::ZERO;
        self.players[0].player.reset_fall();
        self.players[0].let_go_grapple(); // Tier 3 S8g: this lets go of a grapple rope (and drops a pending press).
        if self.joined_push_only {
            return;
        }
        let np_cx = (pos.x.floor() as i32).div_euclid(cs);
        let np_cz = (pos.z.floor() as i32).div_euclid(cs);
        for dx in -2..=2 {
            for dz in -2..=2 {
                let cx = np_cx + dx;
                let cz = np_cz + dz;
                if !self.loaded_columns.contains(&(cx, cz)) {
                    load_column_blocks(&mut self.world, cx, cz, &self.biome_gen, true);
                    crate::lighting::run_initial_pass_for_column(&mut self.world, cx, cz, &self.registry);
                    self.loaded_columns.insert((cx, cz));
                    self.chunk_intake.column_held((cx, cz));
                }
            }
        }
    }

    /// Drain up to `budget` columns from `load_queue`: generate (if missing),
    /// light, register water, scatter mobs, then mesh the column + re-mesh its
    /// already-loaded neighbours' boundaries (matching `stream_chunks`). Returns
    /// the remaining queue length.
    pub(crate) fn step_load(&mut self, budget: usize) -> usize {
        let mut done = 0;
        // The columns this call brings in are meshed together, once, after
        // all of them are generated and lit (`stream_mesh`).
        let mut batch = Vec::new();
        while done < budget {
            let Some((cx, cz)) = self.load_queue.pop_front() else { break };
            // B2a — a column the server is pushing is the server's: never
            // generated over, and counted loaded only once whole
            // (`chunk_intake`), which lights and meshes it. (B2b fix D1: one
            // the server has yet to decide is generated like any other.)
            if self.chunk_intake.holds_pushed((cx, cz)) {
                done += 1;
                continue;
            }
            self.load_column_unmeshed(cx, cz);
            batch.push((cx, cz));
            done += 1;
        }
        self.mesh_stream_batch(&batch, crate::stream_mesh::MeshPolicy::LOADING);
        self.load_queue.len()
    }

    /// Load one column the way the loading screen does (meshing everything
    /// inline, `MeshPolicy::LOADING`). That is not only behind the loading
    /// screen: `apply_world_deltas` calls it in play for a local column a
    /// block change or pushed chunk lands on, so the whole cost (generation,
    /// lighting and up to 30 section meshes) falls in that one frame. It
    /// restores the column if evicted, else generates it; light it, register its water, lava and
    /// fire, scatter its wildlife, mesh it and the seams of its loaded
    /// neighbours, and mark it loaded. Shared by `step_load`, the spawn
    /// ring's local columns (`join_ring_pending`) and a block change or a
    /// pushed chunk for a local column not generated yet
    /// (`apply_world_deltas`, B2b). A local column has its check queued
    /// (`ChunkIntake::column_held`); a caller about to land a server change
    /// on it checks it first (`check_column_now`).
    pub(crate) fn load_one_column(&mut self, cx: i32, cz: i32) {
        self.load_column_unmeshed(cx, cz);
        self.mesh_stream_batch(&[(cx, cz)], crate::stream_mesh::MeshPolicy::LOADING);
    }

    /// [`Self::load_one_column`] without the meshing: restore or generate,
    /// light, register fluids and fire, scatter wildlife, mark loaded. The
    /// caller meshes the column (alone or with its batch) afterwards.
    pub(crate) fn load_column_unmeshed(&mut self, cx: i32, cz: i32) {
        // Spec 02 §7.5 — restore an evicted column first (it wins over any
        // world-gen spill a neighbour left); generate only if neither.
        self.column_sims().load_queued(cx, cz);
        self.chunk_intake.column_held((cx, cz));
    }

    /// B2a — apply a joined session's world deltas in arrival order: each
    /// pushed chunk (`chunk_intake`) between the server block changes that
    /// came before and after it, then run up to `check_budget` of the queued
    /// column checks (B2b, `ChunkIntake::run_checks`), then light and mesh up
    /// to `relight_budget` pushed columns. A server change or a pushed chunk
    /// for a column whose check is pending checks it first, outside that
    /// budget — but at most `forced_checks` distinct columns a frame
    /// (B2b fix-2 N3, `ChunkIntake::plan_deltas`): the step that would force
    /// the next, and everything after it, waits for the next frame, and what
    /// the forced checks cost comes off `check_budget`. A change for a column
    /// this client doesn't hold is dropped (Phase B1 review): applying it
    /// would conjure a stray chunk that its own generation later skips — the
    /// push brings such columns whole.
    /// Carrier fix (review Major 1) — a pack or quest flight can retire in
    /// here, so a refill change held through it is settled at once, before
    /// any later tick spends from the window or any press reads its digest
    /// (`settle_held_auto_refill`).
    pub(crate) fn apply_world_deltas(
        &mut self,
        chunks: Vec<(usize, crate::chunk_intake::StreamItem)>,
        changes: &[crate::protocol::BlockChange],
        relight_budget: usize,
        check_budget: usize,
        forced_checks: usize,
    ) {
        self.apply_world_deltas_now(chunks, changes, relight_budget, check_budget, forced_checks);
        self.settle_held_auto_refill();
    }

    fn apply_world_deltas_now(
        &mut self,
        chunks: Vec<(usize, crate::chunk_intake::StreamItem)>,
        changes: &[crate::protocol::BlockChange],
        relight_budget: usize,
        check_budget: usize,
        forced_checks: usize,
    ) {
        let mut forced_spent = 0;
        let mut departed_fall: Option<crate::falling_blocks::view::Departed> = None;
        for step in self.chunk_intake.plan_deltas_held(chunks, changes, forced_checks, Some(&self.loaded_columns)) {
            // Pair evidence lives only across consecutive applied changes in
            // this intake pass. A chunk, receipt or skipped edit breaks it.
            let previous_fall = departed_fall.take();
            match step {
                crate::chunk_intake::Delta::RebaseFence(cut) => {
                    if let Some(remote) = &mut self.remote_client {
                        remote.apply_recovery_fence(cut);
                    }
                }
                crate::chunk_intake::Delta::ActionReceipt(receipt) => {
                    if let Some(remote) = &mut self.remote_client {
                        remote.apply_action_receipt(receipt);
                    }
                }
                crate::chunk_intake::Delta::QuestResult(packet) => {
                    let intake = self.remote_client.as_mut().map(|remote| remote.apply_quest_result_intake(&packet));
                    match intake {
                        Some(Ok(true)) => {
                            let (count, bytes) = self.remote_client.as_ref().map_or((0, 0), |remote| remote.pack_retained_usage());
                            if let Err(reason) = self.window_inbox.add_bounded(vec![crate::remote_client::RequestOutcome::Quest(packet)], Vec::new(), Vec::new(), (count, bytes.saturating_add(self.chunk_intake.carried_metadata_bytes()))) {
                                log::warn!("Quest result inbox refused: {reason}");
                                if let Some(remote) = &mut self.remote_client { remote.state = crate::remote_client::ConnectionState::Failed(crate::remote_client::HOST_BAD_WORLD_DATA.to_string()); }
                            }
                        },
                        Some(Err(reason)) => {
                            log::warn!("Quest result intake failed: {reason}");
                            if let Some(remote) = &mut self.remote_client { remote.state = crate::remote_client::ConnectionState::Failed(crate::remote_client::HOST_BAD_WORLD_DATA.to_string()); }
                        }
                        _ => {}
                    }
                }
                crate::chunk_intake::Delta::PackResult(packet) => {
                    let intake = self.remote_client.as_mut().map(|remote| remote.apply_pack_result_intake(&packet));
                    match intake {
                        Some(Ok(true)) => {
                            let (count, bytes) = self.remote_client.as_ref().map_or((0, 0), |remote| remote.pack_retained_usage());
                            if let Err(reason) = self.window_inbox.add_bounded(vec![crate::remote_client::RequestOutcome::Pack(packet)], Vec::new(), Vec::new(), (count, bytes.saturating_add(self.chunk_intake.carried_metadata_bytes()))) {
                                log::warn!("Pack result inbox refused: {reason}");
                                if let Some(remote) = &mut self.remote_client { remote.state = crate::remote_client::ConnectionState::Failed(crate::remote_client::HOST_BAD_WORLD_DATA.to_string()); }
                            }
                        },
                        Some(Err(reason)) => {
                            log::warn!("Pack result intake failed: {reason}");
                            if let Some(remote) = &mut self.remote_client { remote.state = crate::remote_client::ConnectionState::Failed(crate::remote_client::HOST_BAD_WORLD_DATA.to_string()); }
                        }
                        _ => {}
                    }
                }
                crate::chunk_intake::Delta::Chunk(pkt) => {
                    // B2b fix D3 (review MEDIUM-1) — a chunk pushed into a
                    // column noted local but not generated yet (an overflow
                    // resync) overlays the generated column, never a void.
                    if let Some(col) =
                        self.chunk_intake.generate_before_chunk(&pkt, &self.loaded_columns, &self.world)
                    {
                        self.load_one_column(col.0, col.1);
                    }
                    // B2b fix LOW-2 — a push into a column whose check is
                    // pending checks it first: the push replaces what it is
                    // checked by.
                    let check = self.chunk_intake.check_before_chunk(
                        &mut self.world,
                        &self.loaded_columns,
                        &self.biome_gen,
                        &pkt,
                    );
                    forced_spent += check.cost();
                    if check.let_go() {
                        self.unload_let_go_column((pkt.cx, pkt.cz));
                    }
                    self.chunk_intake.apply(
                        &mut self.world,
                        &mut self.loaded_columns,
                        &self.registry,
                        &pkt,
                    );
                }
                crate::chunk_intake::Delta::Local(col, hash) => {
                    // B2b — a note confirms a column: one already held has
                    // its check queued now, one not generated yet when it is.
                    self.chunk_intake.note_local(col, hash);
                    if self.loaded_columns.contains(&col) {
                        self.chunk_intake.column_held(col);
                    }
                }
                crate::chunk_intake::Delta::Change(bc) => {
                    let bc = &bc;
                    // B2b — a change for a column the server said is
                    // local but this client has not generated yet: the
                    // column first (the full load path), then the change
                    // — never a stray chunk.
                    if let Some(col) =
                        self.chunk_intake.generate_before(bc, &self.loaded_columns, &self.world)
                    {
                        self.load_one_column(col.0, col.1);
                    }
                    // A local column whose check is pending is checked
                    // before the change lands (at most `forced_checks`
                    // columns a frame: the planner held back the rest).
                    forced_spent += self.check_column_now(column_of_block(bc.x, bc.z));
                    // A part-pushed column is not loaded yet, but the
                    // server sends changes only to chunks it has pushed.
                    if !remote_change_is_loaded(&self.loaded_columns, &self.world, bc.x, bc.z)
                        && !self.chunk_intake.holds_chunk(crate::state_outbox::chunk_of(bc))
                    {
                        continue;
                    }
                    // Task 2b — a joiner asks the host to flip a lever and
                    // waits for the broadcast, so the latch arrives as a
                    // metadata bit rather than a local mutation.
                    // `apply_remote_block_change` folds that bit back into
                    // the device (it is the shared apply point for this
                    // loop and the host's loopback loop), or this client's
                    // own still duplicated power sim would darken the
                    // host's lit wire the moment anything nearby dirtied
                    // the network.
                    let old_block = self.world.get_block(bc.x, bc.y, bc.z);
                    // Tier 3 S1 (§3.1): a Hearth sent into a cell where this client's copy holds none,
                    // just after this seat tried to break it, is a refused break: the line says why.
                    if bc.new_block == crate::block::HEARTH && old_block != crate::block::HEARTH {
                        self.note_hearth_sent_back([bc.x, bc.y, bc.z]);
                    }
                    if apply_joined_change(&mut self.world, &mut self.water, &mut self.lava, old_block, bc) {
                        if let Some(source) = previous_fall {
                            source.arrive(&mut self.world, bc, old_block, self.tick_counter);
                        }
                        departed_fall = crate::falling_blocks::view::Departed::from_change(bc, old_block);
                        if old_block != bc.new_block && crate::canopy::species(bc.new_block) != 0 && self.joined() {
                            self.world.preserve_leaf_colour(bc.x, bc.y, bc.z);
                        }
                        self.rebuild_chunk_at(bc.x, bc.y, bc.z);
                        // pt1124 review 12 — a torch broken (or dropped) on the
                        // server takes its light here too, and the sections
                        // the light reached are redrawn.
                        if crate::lighting::relight_received_change(&mut self.world, (bc.x, bc.y, bc.z), old_block, bc.new_block, &self.registry) {
                            self.rebuild_chunks_for_lighting(bc.x, bc.y, bc.z);
                        }
                    }
                }
                crate::chunk_intake::Delta::View(v) => {
                    // C3b-2 — a block entity's view lands like a change: in a
                    // column this client holds (a local one not generated yet
                    // is generated first), after the snapshot it updates.
                    let [x, y, z] = v.cell;
                    if let Some(col) = self.chunk_intake.generate_before_at(x, z, &self.loaded_columns, &self.world) {
                        self.load_one_column(col.0, col.1);
                    }
                    if !remote_change_is_loaded(&self.loaded_columns, &self.world, x, z)
                        && !self.chunk_intake.holds_chunk(crate::state_outbox::chunk_of_cell((x, y, z)))
                    {
                        continue;
                    }
                    if crate::block_views::apply_view(&mut self.world, &self.registry, &v) {
                        // A frame's item is drawn; a campfire's raid tint is
                        // drawn on its smoke pillar above.
                        self.rebuild_chunk_at(x, y, z);
                        if v.kind == crate::protocol::BlockViewKind::Campfire {
                            self.rebuild_chunk_at(x, y + crate::campfire::SMOKE_PILLAR_HEIGHT, z);
                        }
                    }
                }
                crate::chunk_intake::Delta::Attachment(a) => {
                    // C3c-3b — a face attachment as the server's world now
                    // holds it, landing like a view: in a column this client
                    // holds, after the snapshot it updates, as a render stub.
                    let (x, y, z) = (a.x, a.y, a.z);
                    if let Some(col) = self.chunk_intake.generate_before_at(x, z, &self.loaded_columns, &self.world) {
                        self.load_one_column(col.0, col.1);
                    }
                    if !remote_change_is_loaded(&self.loaded_columns, &self.world, x, z)
                        && !self.chunk_intake.holds_chunk(crate::state_outbox::chunk_of_cell((x, y, z)))
                    {
                        continue;
                    }
                    if crate::chunk_intake::apply_attachment_change(&mut self.world, &a) {
                        self.rebuild_chunk_at(x, y, z);
                    }
                }
            }
        }
        // B2b fix LOW-3 — the queued column checks, within the frame's budget.
        for col in self.chunk_intake.run_checks(
            &mut self.world,
            &self.biome_gen,
            &self.loaded_columns,
            check_budget.saturating_sub(forced_spent),
        ) {
            self.unload_let_go_column(col);
        }
        // B2a verify NEW-2 — a column given up on (a chunk that did not
        // decode) loses its meshes with its blocks.
        for col in self.chunk_intake.take_discarded() {
            self.drop_column_meshes(col);
        }
        self.finish_pushed_columns(relight_budget);
    }

    /// Remove every mesh of column `col` from the renderer.
    pub(crate) fn drop_column_meshes(&mut self, col: (i32, i32)) {
        // Every way a joined client lets a column go passes here; the people
        // terms its server told it for the column go with it (Tier 2 S10).
        if let Some(rc) = self.remote_client.as_mut() {
            rc.region_people_mut().forget(col.0, col.1);
        }
        // Every mesh kind, including the transparent one (leaves, glass) and
        // the micro-model instance buffers and far billboards: else they leak
        // GPU buffers and render stale until the column reloads.
        for cy in 0..=MAX_CHUNK_Y {
            let key = (col.0, cy, col.1);
            self.renderer.drop_section(key);
            self.dirty_mesh_chunks.remove(&key);
        }
        self.refresh_dropped_contacts(col);
    }

    /// B2a — the light pass, fluid/fire rescan and meshing of up to `budget`
    /// pushed columns (oldest first), and the seams of their loaded
    /// neighbours — what `step_load` does for a generated column. A pushed
    /// chunk is in the world (physics stands on it) from the moment it is
    /// applied; until its column comes up here the previous mesh shows.
    pub(crate) fn finish_pushed_columns(&mut self, budget: usize) {
        let mut batch = Vec::new();
        for (cx, cz) in self.chunk_intake.take_relight(budget) {
            crate::lighting::run_initial_pass_for_column(&mut self.world, cx, cz, &self.registry);
            self.water.forget_column(cx, cz);
            self.water.register_joined_column_sources(cx, cz, &self.world);
            self.lava.forget_column(cx, cz);
            self.lava.register_column_sources(cx, cz, &self.world);
            self.fire.register_column_fires(cx, cz, &self.world, self.tick_counter);
            batch.push((cx, cz));
        }
        // A pushed all-air chunk leaves its section absent
        // (`ChunkIntake::apply`), which the mesh plan skips: its old mesh goes
        // here, whatever the kind of the sections that are present.
        for &(cx, cz) in &batch {
            for cy in 0..=MAX_CHUNK_Y {
                if !self.world.has_chunk(cx, cy, cz) {
                    self.drop_section_meshes((cx, cy, cz));
                }
            }
        }
        // One mesh per section for the whole batch; an all-air section that
        // the push emptied loses its old mesh (`StreamMeshPlan::vacated`).
        self.mesh_stream_batch(&batch, crate::stream_mesh::MeshPolicy::STREAMING);
    }

    /// B2a — a joined session's loading screen: take in what the server has
    /// pushed so far and answer how many of the spawn ring's columns
    /// (`join_ring_wait`) are still incomplete — `0` once all are, or once the
    /// wait passes [`JOIN_RING_WAIT_LIMIT`] (logged: the player then lands on
    /// its own generation, and the push catches up in play).
    pub(crate) fn join_ring_pending(&mut self) -> usize {
        let Some((centre, deadline)) = self.join_ring_wait else {
            return 0;
        };
        let Some(client) = self.remote_client.as_mut() else {
            self.join_ring_wait = None;
            return 0;
        };
        client.poll();
        if !client.is_connected() {
            // The link went: stop waiting; play's own handling takes it from here.
            self.join_ring_wait = None;
            return 0;
        }
        let chunks = std::mem::take(&mut client.chunk_queue);
        let changes = std::mem::take(&mut client.pending_block_changes);
        let undecodable = std::mem::take(&mut client.undecodable_chunks);
        self.chunk_intake.count_undecodable(undecodable);
        self.apply_world_deltas(
            chunks,
            &changes,
            crate::loading_screen::LOAD_BUDGET_PER_FRAME,
            LOADING_COLUMN_CHECKS_PER_FRAME,
            LOADING_FORCED_CHECKS_PER_FRAME,
        );
        let r = crate::chunk_push::SPAWN_RING_RADIUS;
        let mut missing = 0;
        for dx in -r..=r {
            for dz in -r..=r {
                let col = (centre.0 + dx, centre.1 + dz);
                // B2b — a ring column the server said is local is generated
                // here, the moment it is told (the load queue passed it by).
                if self.chunk_intake.is_local(col) && !self.loaded_columns.contains(&col) {
                    self.load_one_column(col.0, col.1);
                }
                missing += usize::from(!self.chunk_intake.decided(col));
            }
        }
        if missing == 0 {
            self.join_ring_wait = None;
        } else if web_time::Instant::now() >= deadline {
            log::warn!(
                "The server pushed {} of the 9 spawn columns in {:?}; entering the world anyway",
                9 - missing,
                JOIN_RING_WAIT_LIMIT
            );
            self.join_ring_wait = None;
            missing = 0;
        }
        missing
    }

}

// ── Column-streaming policy (shared: client + dedicated server) ─────────────
//
// One decision, two callers: the client's `GameState::stream_chunks` (anchors =
// its local players, radius = render distance, `STREAM_BUDGET` per frame) and
// the dedicated server's `GameServer::stream_columns` (`server_stream.rs`;
// anchors = every connected player + the world spawn, radius = `--sim-distance`,
// `SERVER_STREAM_BUDGET` per tick). Spec 01 §4.1.2.

/// B2a — the longest a joined session's loading screen waits for the
/// server to push the ground round its spawn ([`super::GameState::join_ring_pending`]).
pub(crate) const JOIN_RING_WAIT_LIMIT: std::time::Duration = std::time::Duration::from_secs(30);

/// B2a — pushed columns a joined session lights and meshes per frame in play
/// (`finish_pushed_columns`); its own streamer does `STREAM_BUDGET` more.
pub(crate) const PUSH_RELIGHT_PER_FRAME: usize = 2;

/// B2b fix LOW-3 — the column checks a joined session runs per frame in play
/// (`ChunkIntake::run_checks`), in column hashes. **Measured** (B2b fix-2 N3,
/// release build, i5-1235U with SHA extensions,
/// `chunk_verdict::tests::measure_check_costs`): one hash of a column's 52 KB
/// of blocks and placed masks is 0.024 ms (a CPU without SHA extensions:
/// roughly ten times that), a scratch generation is 1.52 ms and costs
/// `chunk_intake::SCRATCH_CHECK_COST = 63` hashes more. 16 is 0.4 ms of
/// hashing here (about 4 ms without SHA extensions); a check that finds drift
/// crosses the budget on its own, so a frame holds at most 15 hashes and one
/// scratch, about 2 ms. A whole R 8 area (289 columns) is checked in 18
/// frames, 0.3 s. Forced checks ([`FORCED_CHECKS_PER_FRAME`]) come off it.
pub(crate) const COLUMN_CHECKS_PER_FRAME: usize = 16;

/// B2b fix LOW-3 — the same on a joined session's loading screen, which has
/// no frame rate to keep: the spawn area's notes are checked as they come.
/// 128 hashes are 3.1 ms here (about 30 ms without SHA extensions), and
/// nothing has drifted yet on a column just generated, so a scratch is rare.
pub(crate) const LOADING_COLUMN_CHECKS_PER_FRAME: usize = 128;

/// B2b fix-2 N3 — the distinct columns a joined session's frame in play
/// checks synchronously because a server change or a pushed chunk is about
/// to land on them (`ChunkIntake::plan_deltas`); the step that would force
/// the next waits for the next frame, with everything after it. Each is a
/// hash (0.024 ms) and, only if the joiner has written to the column, a
/// scratch (1.52 ms more): 8 are 0.2 ms typically (2 ms without SHA
/// extensions) and, if every one had drifted, about 12 ms, a frame's worth
/// and a case that needs eight columns of the joiner's own writes noted at
/// once. A burst of 289 pending columns drains in 36 frames, 0.6 s.
pub(crate) const FORCED_CHECKS_PER_FRAME: usize = 8;

/// B2b fix-2 N3 — the same on the loading screen: 64 are 1.5 ms here.
pub(crate) const LOADING_FORCED_CHECKS_PER_FRAME: usize = 64;

/// Extra columns (Chebyshev) a loaded column may sit beyond the streaming
/// radius before it unloads, so a player pacing along a column border doesn't
/// thrash load/unload.
pub(crate) const UNLOAD_HYSTERESIS: i32 = 2;

/// The column `(cx, cz)` holding block `(x, _, z)`.
pub(crate) fn column_of_block(x: i32, z: i32) -> (i32, i32) {
    let cs = CHUNK_SIZE as i32;
    (x.div_euclid(cs), z.div_euclid(cs))
}

/// The column `(cx, cz)` holding world position `pos`.
pub(crate) fn column_of(pos: glam::Vec3) -> (i32, i32) {
    let cs = CHUNK_SIZE as i32;
    (
        (pos.x.floor() as i32).div_euclid(cs),
        (pos.z.floor() as i32).div_euclid(cs),
    )
}

/// Is this loaded column a "void column" — normal terrain with no bedrock floor
/// (the floor-grid-holes bug)? Normal terrain worlds floor every column with
/// bedrock at y=0 (`biome_block_at` is unconditional there); flat/Workshop
/// worlds floor at other Ys, so y=0 bedrock isn't their "is this generated?"
/// signal and they never report void. A streamer re-queues a void column: the
/// plain `!loaded` guard alone never revisits it, so a generate/bookkeeping
/// divergence (e.g. a column marked loaded because a save held only a stray
/// chunk of it) would stay a permanent hole. Re-running `generate_column` is
/// idempotent (it skips already-filled chunks).
pub(crate) fn is_void_column(world: &crate::world::World, cx: i32, cz: i32) -> bool {
    let cs = CHUNK_SIZE as i32;
    !world.is_workshop
        && !world.has_flat_floor()
        && world.get_block(cx * cs + 8, 0, cz * cs + 8) != crate::block::BEDROCK
}

/// One streaming step's decision (see [`plan_stream_step`]).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct StreamStep {
    /// Columns to (re)load now, nearest first, at most `budget` of them.
    pub load: Vec<(i32, i32)>,
    /// How many columns wanted loading before the budget cut (`>= load.len()`).
    pub pending: usize,
    /// How many of those were loaded-but-void columns being re-generated.
    pub healed: usize,
    /// Loaded columns outside every anchor's `radius + UNLOAD_HYSTERESIS`.
    pub unload: Vec<(i32, i32)>,
}

/// A streaming anchor: a column, and how far round it is kept loaded: in a
/// square (Chebyshev, in columns) or, for `round`, a circle (Euclidean on
/// column indices, [`crate::camera::column_in_round_range`]).
///
/// Round is for a client's OWN players only (Perf B2): a circle loads ~14-28%
/// fewer columns and the fog is circular anyway. Its radius is
/// [`round_load_columns`] (the render distance + 1, the radius the draw range
/// uses), so the circle never loads less than is drawn and the world's edge
/// stays inside the fog on the diagonals. A joiner's pushed columns are
/// the server's square, and the lent joiners' sim blocks and the dedicated
/// server's streamer keep their squares, so those anchors stay square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StreamAnchor {
    pub col: (i32, i32),
    pub radius: i32,
    pub round: bool,
}

impl StreamAnchor {
    /// Kept loaded in a square of `radius` columns.
    pub(crate) fn square(col: (i32, i32), radius: i32) -> Self {
        Self { col, radius, round: false }
    }

    /// Kept loaded in a circle of `radius` columns.
    #[cfg(test)]
    pub(crate) fn round(col: (i32, i32), radius: i32) -> Self {
        Self { col, radius, round: true }
    }

    /// Is column `(cx, cz)` inside this anchor's load range?
    pub(crate) fn wants(&self, cx: i32, cz: i32) -> bool {
        let (dx, dz) = (i64::from(cx) - i64::from(self.col.0), i64::from(cz) - i64::from(self.col.1));
        if self.round {
            crate::camera::column_in_round_range_wide(dx, dz, self.radius)
        } else {
            dx.abs() <= i64::from(self.radius) && dz.abs() <= i64::from(self.radius)
        }
    }

    /// Is column `(cx, cz)` beyond this anchor's unload reach: its load range
    /// plus `slack` columns (a round anchor lets go past `(radius + 1.5)`
    /// columns instead, see [`round_beyond_unload_reach`])?
    fn lets_go(&self, cx: i32, cz: i32, slack: i32) -> bool {
        let (dx, dz) = (i64::from(cx) - i64::from(self.col.0), i64::from(cz) - i64::from(self.col.1));
        if self.round {
            round_beyond_unload_reach(dx, dz, self.radius)
        } else {
            let reach = i64::from(self.radius) + i64::from(slack);
            dx.abs() > reach || dz.abs() > reach
        }
    }
}

/// Is a column `(dx, dz)` columns from a round anchor of load radius `r` past
/// its unload circle, `dx² + dz² > (r + 1.5)²`?
///
/// The margin has to cover a diagonal step of the anchor: a column at distance
/// `<= r` from A is at most `r + sqrt(2)` from A + (1, 1), so a margin of one
/// column (the first cut) unloaded columns that the step back wanted again,
/// every time a player crossed a column corner. `1.5 > sqrt(2)`, and the test
/// is done in integers as `4 * (dx² + dz²) > (2r + 3)²`. Exact in `i128`.
pub(crate) fn round_beyond_unload_reach(dx: i64, dz: i64, r: i32) -> bool {
    let reach = 2 * i128::from(r.max(0)) + 3;
    let (dx, dz) = (i128::from(dx), i128::from(dz));
    4 * (dx * dx + dz * dz) > reach * reach
}

/// How far round each joiner's server body a LENDING host's client streamer
/// keeps its world loaded (D1 review fix 1): the dedicated server's default
/// sim distance, so a joiner on a lent world is simulated over the same ground
/// a dedicated server would give them — physics, reach, mob AI and spawning
/// round them all need loaded columns, and the server's own copy that used to
/// hold them is gone.
pub(crate) const LENT_JOINER_SIM_DISTANCE: i32 = crate::server_stream::DEFAULT_SIM_DISTANCE;

/// Final review fix 1 — the ring a dead joiner's spawn column is kept loaded
/// at: its 3x3. A respawn stands the body on the spawn column's ground and
/// the body then steps on the columns about it; once alive, the joiner's own
/// body anchors the full [`LENT_JOINER_SIM_DISTANCE`] block.
pub(crate) const RESPAWN_ANCHOR_RADIUS: i32 = 1;

/// The load radius (in columns) of a client's own round anchor for a render
/// distance: the draw range's radius ([`crate::camera::chunk_draw_columns`],
/// `rd + 1`), never less. With the radius at `rd` the nearest unloaded ground
/// on a diagonal was 45..236 blocks from an eye on a column corner against a
/// fog end of 64..256, a half-fogged jagged edge; at `rd + 1` it is within
/// about 7 blocks of the fog end (at least 78% fogged), and the circle still
/// loads ~14% fewer columns than the square at rd 10.
pub(crate) fn round_load_columns(render_distance: i32) -> i32 {
    crate::camera::chunk_draw_columns(render_distance)
}

/// The anchors a client's streamer keeps loaded round: every local player's
/// column at the render distance (a circle of `round_load_columns` when `round_local`: not on a joined
/// client, whose pushed columns are the server's square) and — on a world it lends its server (D1;
/// `joiner_cols` is empty otherwise, see `HostedServer::lent_joiner_columns`)
/// — every joiner's server-body column at [`LENT_JOINER_SIM_DISTANCE`], and
/// every dead joiner's spawn column (`respawn_cols`, see
/// `HostedServer::lent_respawn_columns`) at [`RESPAWN_ANCHOR_RADIUS`]. The
/// lent world IS the server's, so a column only the host's players were
/// keeping would otherwise unload under a joiner the moment the host walked
/// away: the body falls through, its edits are refused as Unloaded.
pub(crate) fn client_stream_anchors(
    local_cols: &[(i32, i32)],
    render_distance: i32,
    round_local: bool,
    joiner_cols: &[(i32, i32)],
    respawn_cols: &[(i32, i32)],
) -> Vec<StreamAnchor> {
    local_cols
        .iter()
        .map(|&col| StreamAnchor {
            col,
            radius: if round_local { round_load_columns(render_distance) } else { render_distance },
            round: round_local,
        })
        .chain(
            joiner_cols
                .iter()
                .map(|&col| StreamAnchor::square(col, LENT_JOINER_SIM_DISTANCE)),
        )
        .chain(
            respawn_cols
                .iter()
                .map(|&col| StreamAnchor::square(col, RESPAWN_ANCHOR_RADIUS)),
        )
        .collect()
}

/// [`plan_stream_step_for`] with one `radius` for every anchor (the dedicated
/// server's streamer).
// Reached only from native hosting / the dedicated server.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn plan_stream_step(
    anchors: &[(i32, i32)],
    nearest_to: &[(i32, i32)],
    radius: i32,
    budget: usize,
    loaded: &ahash::AHashSet<(i32, i32)>,
    needs_reload: impl FnMut(i32, i32) -> bool,
) -> StreamStep {
    let anchors: Vec<StreamAnchor> =
        anchors.iter().map(|&col| StreamAnchor::square(col, radius)).collect();
    plan_stream_step_for(&anchors, nearest_to, budget, loaded, needs_reload)
}

/// The column-streaming decision, pure.
///
/// Needed = every column within its anchor's `radius` (Chebyshev) of any
/// `anchors` column. Wanted = needed columns not in `loaded`, plus loaded ones
/// `needs_reload` flags (the void self-heal). Wanted columns are ordered by
/// squared distance to the NEAREST `nearest_to` column, ties broken by
/// `(cx, cz)` so the order is deterministic, and the first `budget` are
/// returned in `load`. `unload` is every loaded column beyond EVERY anchor's
/// own `radius + UNLOAD_HYSTERESIS` ([`columns_outside_anchors`]).
///
/// `nearest_to` is separate from `anchors` on purpose: the client orders by
/// player 0 (and, lending, its joiners — see `stream_chunks`), so its
/// split-screen players load after player 0's nearer columns, as before; the
/// server orders by every anchor, so each player's own column (distance 0)
/// always loads first.
pub(crate) fn plan_stream_step_for(
    anchors: &[StreamAnchor],
    nearest_to: &[(i32, i32)],
    budget: usize,
    loaded: &ahash::AHashSet<(i32, i32)>,
    mut needs_reload: impl FnMut(i32, i32) -> bool,
) -> StreamStep {
    let mut needed = ahash::AHashSet::new();
    for anchor in anchors {
        let (ax, az) = anchor.col;
        let radius = anchor.radius;
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if anchor.wants(ax + dx, az + dz) {
                    needed.insert((ax + dx, az + dz));
                }
            }
        }
    }
    let mut wanted: Vec<(i64, i32, i32)> = Vec::new();
    let mut healed = 0usize;
    for &(cx, cz) in &needed {
        let is_loaded = loaded.contains(&(cx, cz));
        let void = is_loaded && needs_reload(cx, cz);
        if is_loaded && !void {
            continue;
        }
        healed += usize::from(void);
        // i64: a far teleport puts columns ~10^5 apart, whose square overflows i32.
        let d = nearest_to
            .iter()
            .map(|&(px, pz)| {
                let (dx, dz) = (i64::from(cx - px), i64::from(cz - pz));
                dx * dx + dz * dz
            })
            .min()
            .unwrap_or(0);
        wanted.push((d, cx, cz));
    }
    let pending = wanted.len();
    wanted.sort_unstable();
    wanted.truncate(budget);
    StreamStep {
        load: wanted.into_iter().map(|(_, cx, cz)| (cx, cz)).collect(),
        pending,
        healed,
        unload: columns_outside_anchors(loaded, anchors, UNLOAD_HYSTERESIS),
    }
}

/// The world-side state a column stream-in / stream-out touches, borrowed
/// from whichever side streams it (the client's `GameState` or the dedicated
/// `GameServer`), so the per-column steps can't drift between them (the
/// `block_machines::MachineCtx` pattern). Rendering stays with the caller.
pub(crate) struct ColumnSims<'a> {
    pub world: &'a mut crate::world::World,
    pub loaded: &'a mut ahash::AHashSet<(i32, i32)>,
    pub registry: &'a crate::block::BlockRegistry,
    pub biome_gen: &'a crate::biome::BiomeGenerator,
    pub water: &'a mut crate::water::WaterSystem,
    pub lava: &'a mut crate::lava::LavaSystem,
    pub fire: &'a mut crate::fire::FireSystem,
    pub ecs: &'a mut hecs::World,
    /// The caller's monotonic tick counter (fire timestamps).
    pub tick: u64,
}

impl ColumnSims<'_> {
    /// Stream a column in: [`Self::load_terrain`], then scatter its wildlife.
    pub(crate) fn stream_in(&mut self, cx: i32, cz: i32) {
        self.load_terrain(cx, cz);
        crate::entity::scatter_mobs_in_column(self.ecs, cx, cz, self.world, self.biome_gen);
    }

    /// The terrain half of [`Self::stream_in`]: restore the column from the
    /// evicted store, else generate it (Spec 02 §7.5 — `load_column_blocks`
    /// with `regen_present`, which also heals a void column); run the light
    /// pass (Spec 30: light isn't persisted, and mob spawning + crop growth
    /// read it); register its water, lava and fire; mark it loaded. A LAN /
    /// online host's server loads the columns round its joiners with this
    /// alone (`GameServer::ensure_column_loaded`): it scatters no wildlife on
    /// the server, as its `initial_load` region has none either.
    pub(crate) fn load_terrain(&mut self, cx: i32, cz: i32) {
        load_column_blocks(self.world, cx, cz, self.biome_gen, true);
        self.settle(cx, cz);
    }

    /// One column of a world load's queue (`GameState::step_load`): restore
    /// it if evicted, else generate it unless it already holds blocks (read
    /// from disk), then light it, register its water, lava and fire, scatter
    /// its wildlife and mark it loaded. The queue runs nearest first, and a
    /// column's light pass spills into the next columns before their turn
    /// (`load_column_blocks` says why that must not stop them generating).
    pub(crate) fn load_queued(&mut self, cx: i32, cz: i32) {
        load_column_blocks(self.world, cx, cz, self.biome_gen, false);
        self.settle(cx, cz);
        crate::entity::scatter_mobs_in_column(self.ecs, cx, cz, self.world, self.biome_gen);
    }

    /// Light a column whose blocks are in, register its fluids and fires, and
    /// mark it loaded.
    fn settle(&mut self, cx: i32, cz: i32) {
        crate::lighting::run_initial_pass_for_column(self.world, cx, cz, self.registry);
        self.water.register_column_sources(cx, cz, self.world);
        self.lava.register_column_sources(cx, cz, self.world);
        self.fire.register_column_fires(cx, cz, self.world, self.tick);
        self.loaded.insert((cx, cz));
    }

    /// Stream a column out: unmark it, reclaim its scattered wildlife so
    /// re-entry re-scatters a fresh set rather than piling onto the old
    /// (engine audit B — tamed pets / villagers / golems aren't `Scattered`, so
    /// they survive, frozen) and its night-spawned hostiles (never saved),
    /// forget its water and lava sources (stream-in re-registers them), and
    /// evict its blocks: edited / saved columns go to the evicted store (and
    /// are still written by every save path); pristine world-gen is dropped
    /// (Spec 02 §7.5).
    pub(crate) fn stream_out(&mut self, cx: i32, cz: i32) {
        self.loaded.remove(&(cx, cz));
        crate::entity::despawn_mobs_in_column(self.ecs, cx, cz);
        self.water.forget_column(cx, cz);
        self.lava.forget_column(cx, cz);
        unload_column_blocks(self.world, cx, cz);
    }
}

/// Apply a joined client's live cell delta. Bucket aim uses the source sets,
/// so a pour, a collection and even a change of depth alone must update them
/// between column scans. Evicted columns get their scan on return.
fn apply_joined_change(
    world: &mut crate::world::World,
    water: &mut crate::water::WaterSystem,
    lava: &mut crate::lava::LavaSystem,
    old: crate::block::BlockId,
    bc: &crate::protocol::BlockChange,
) -> bool {
    let changed = world.apply_remote_block_change(bc);
    if (crate::block::is_fluid(old) || crate::block::is_fluid(bc.new_block)) && !world.is_evicted_at(bc.x, bc.z) {
        water.mirror_cell(bc);
        lava.mirror_cell(bc);
    }
    changed
}

/// Phase B1 review — does a server block change for block `(x, z)` land in a
/// column this client holds? A loaded column, or an evicted one (the write goes
/// through to the evicted store, so a later restore is current). Anywhere else
/// `World::set_block` conjures a stray chunk that this client's own generation
/// later skips, leaving a 16³ hole (and a LAN host's save keeps it).
pub(crate) fn remote_change_is_loaded(
    loaded: &ahash::AHashSet<(i32, i32)>,
    world: &crate::world::World,
    x: i32,
    z: i32,
) -> bool {
    let cs = CHUNK_SIZE as i32;
    loaded.contains(&(x.div_euclid(cs), z.div_euclid(cs))) || world.is_evicted_at(x, z)
}

/// Phase B1 review — keep a server block change for a column this client has
/// not loaded: generate the column, apply the change, evict it (Spec 02 §7.5:
/// an edited column is kept in the evicted store and written by every save; a
/// change that matches world-gen keeps nothing). For the LAN host, whose world
/// is the save of record: a joiner's edit near the spawn while the host is
/// away must not be lost. Joiners drop such changes instead (Spec 04 §4.1).
pub(crate) fn apply_remote_change_to_unloaded_column(
    world: &mut crate::world::World,
    biome_gen: &crate::biome::BiomeGenerator,
    bc: &crate::protocol::BlockChange,
) {
    let cs = CHUNK_SIZE as i32;
    let (cx, cz) = (bc.x.div_euclid(cs), bc.z.div_euclid(cs));
    load_column_blocks(world, cx, cz, biome_gen, true);
    world.apply_remote_block_change(bc);
    unload_column_blocks(world, cx, cz);
}

/// Columns in `loaded` that are beyond their anchor's reach from EVERY anchor
/// — the ones a streamer unloads. A square anchor's reach is `radius + slack`
/// (Chebyshev, per axis); a round anchor's is `radius + 1.5` columns
/// ([`round_beyond_unload_reach`], Euclidean).
pub(crate) fn columns_outside_anchors(
    loaded: &ahash::AHashSet<(i32, i32)>,
    anchors: &[StreamAnchor],
    slack: i32,
) -> Vec<(i32, i32)> {
    // Tick determinism (Spec 01 §4.1.4): stream-out despawns each column's
    // wildlife, and despawn order is the hecs free list, which picks the ids
    // of the next spawns (and mob AI rolls hash ids). Position order.
    let mut out: Vec<(i32, i32)> = loaded
        .iter()
        .filter(|&&(cx, cz)| anchors.iter().all(|a| a.lets_go(cx, cz, slack)))
        .copied()
        .collect();
    out.sort_unstable();
    out
}

/// `begin_load`'s queue: every column in `held` (the saved columns the load
/// put in, marked by [`mark_held_columns_loaded`]) and every column within
/// load range of `centre` (a circle of [`round_load_columns`]`(rd)` when
/// `round`, else the `rd` square), nearest first.
pub(crate) fn load_queue_order(
    held: &ahash::AHashSet<(i32, i32)>,
    (fpx, fpz): (i32, i32),
    rd: i32,
    round: bool,
) -> Vec<(i32, i32)> {
    let mut set: ahash::AHashSet<(i32, i32)> = held.iter().copied().collect();
    let reach = if round { round_load_columns(rd) } else { rd };
    for dx in -reach..=reach {
        for dz in -reach..=reach {
            if round && !crate::camera::column_in_round_range(dx, dz, reach) {
                continue;
            }
            set.insert((fpx + dx, fpz + dz));
        }
    }
    let mut cols: Vec<(i32, i32)> = set.into_iter().collect();
    cols.sort_by_key(|&(cx, cz)| {
        let dx = cx - fpx;
        let dz = cz - fpz;
        dx * dx + dz * dz
    });
    cols
}

/// Mark every column holding a chunk of `world` loaded — what a load read in
/// (a world folder, or the web build's unpacked IndexedDB record), so
/// `begin_load` queues all of them, however far from the player, and
/// `step_load` takes each as it is instead of generating over it. A saved
/// column left unmarked was later streamed in by `stream_chunks`, whose
/// `regen_present` generation refilled its mined-out sections and regrew its
/// felled trees (review 2026-11-09, the web resume).
pub(crate) fn mark_held_columns_loaded(world: &crate::world::World, loaded: &mut ahash::AHashSet<(i32, i32)>) {
    for (cx, _cy, cz) in world.chunk_positions() {
        loaded.insert((cx, cz));
    }
}

/// World side of unloading a column (Spec 02 §7.5): edited / saved columns go
/// to the evicted store, pristine ones are dropped. Renderer-free so the
/// stream wiring is unit-tested.
pub(crate) fn unload_column_blocks(world: &mut crate::world::World, cx: i32, cz: i32) {
    world.evict_column(cx, cz);
}

/// World side of (re)loading a column (Spec 02 §7.5): restore an evicted
/// column, else generate. `regen_present = true` is the `stream_chunks` /
/// repair behaviour (`generate_column` runs even over present chunks — it's
/// idempotent and heals void columns); `false` is `step_load`'s (a column that
/// already has chunks, e.g. from disk, is left alone). A restored column is
/// never generated over: that would refill dug-out all-air chunks. Returns
/// true if the column was restored.
pub(crate) fn load_column_blocks(
    world: &mut crate::world::World,
    cx: i32,
    cz: i32,
    biome_gen: &crate::biome::BiomeGenerator,
    regen_present: bool,
) -> bool {
    if world.restore_column(cx, cz) {
        return true;
    }
    // A column counts as read from disk only if it holds a real block: the
    // load queue lights each column as it goes, and an emitter near an edge
    // conjures empty light-only sections in the next, unsaved column before
    // its turn (as do `set_block(AIR)` and `set_placed`). Taken for "loaded",
    // that column was never generated (a flat world or the Workshop lost its
    // floor; Spec 02 §7.5.1, review 2026-11-09). A saved column always holds
    // a block (the break handler refuses bedrock and blasts leave it; no
    // writer writes an empty chunk), short of a `/we set air` over a whole
    // column, which no rule can tell from an unsaved one.
    if regen_present || !world.column_holds_blocks(cx, cz) {
        world.generate_column(cx, cz, biome_gen);
    }
    false
}

/// Should `begin_load` run the FRESH-world setup (spawn placement + the
/// one-time Workshop/Test-Lab kits)? Explicit entry intent, not an inference
/// from the synchronous load result: on WASM `save::load_world` is a stub that
/// ALWAYS fails, so a PWA resume — whose players/world the game_loop poll
/// branch has already restored from IndexedDB (`world_preloaded = true`) —
/// used to fall into FRESH and get its position reset + kit re-dumped on every
/// reload. Pure so the invariant is unit-tested.
/// Spec: docs/superpowers/specs/2026-06-22-begin-load-wasm-resume-position-fix-spec.md
pub(crate) fn fresh_setup_wanted(load_succeeded: bool, world_preloaded: bool) -> bool {
    !load_succeeded && !world_preloaded
}

/// A world's spawn point: where a fresh world places its player, and where a
/// dedicated server starts a joiner (`GameServer::world_spawn`) — one
/// rule, so both agree. Flat/Workshop worlds use the known fixed floor (the
/// biome-height scan would start below y=79 and miss it). A v2 world takes the
/// nearest clear ground to the origin; any later generator searches outward
/// for dry land first ([`crate::spawn_search`], terrain design §10) and takes
/// the nearest clear ground to the column it finds. The columns
/// [`spawn_pregen_columns`] names must be generated first.
pub(crate) fn world_spawn_point(
    world: &crate::world::World,
    biome_gen: &crate::biome::BiomeGenerator,
) -> glam::Vec3 {
    let (sx, sy, sz) = if world.is_workshop || world.has_flat_floor() {
        (8, crate::workshop::WORKSHOP_FLOOR_Y + 1, 8)
    } else {
        let col = crate::spawn_search::world_spawn_column(biome_gen);
        find_surface_spawn(world, biome_gen, col.x, col.z)
    };
    glam::Vec3::new(sx as f32 + 0.5, sy as f32, sz as f32 + 0.5)
}

/// Replace every slot's respawn point that is exactly the legacy default
/// ([`crate::spawn_safety::LEGACY_DEFAULT_SPAWN`]) with the world spawn, the same
/// point a new world starts its player on, which the next save then writes. A
/// spawn from a bed or `/spawnpoint` is any other value and is never touched. The
/// spawn columns are restored or generated first (lit, and noted as loaded and
/// held, as the pregeneration of a fresh world does), but never generated over a
/// column that holds saved blocks (`regen_present = false`). Renderer-free, so a
/// real save loaded into a bare `World` tests it.
pub(crate) fn repair_legacy_spawn_slots(
    world: &mut crate::world::World,
    biome_gen: &crate::biome::BiomeGenerator,
    registry: &crate::block::BlockRegistry,
    loaded_columns: &mut ahash::AHashSet<(i32, i32)>,
    intake: &mut crate::chunk_intake::ChunkIntake,
    players: &mut [crate::player_slot::PlayerSlot],
) {
    use crate::spawn_safety::{restored_spawn, LEGACY_DEFAULT_SPAWN};
    if !players.iter().any(|slot| slot.spawn_pos.to_array() == LEGACY_DEFAULT_SPAWN) {
        return;
    }
    // The bed that would stand exactly under the default point.
    let bed_here = world.get_block(0, 79, 0) == crate::block::BED;
    for (cx, cz) in spawn_pregen_columns(world, biome_gen) {
        if !loaded_columns.contains(&(cx, cz)) {
            load_column_blocks(world, cx, cz, biome_gen, false);
            crate::lighting::run_initial_pass_for_column(world, cx, cz, registry);
            loaded_columns.insert((cx, cz));
            intake.column_held((cx, cz));
        }
    }
    let world_spawn = world_spawn_point(world, biome_gen);
    for slot in players {
        let last = slot.player.pos;
        slot.spawn_pos = restored_spawn(Some(slot.spawn_pos.to_array()), last, bed_here, || world_spawn);
    }
}

/// The block column of the world spawn: the fixed floor of a flat/Workshop
/// world, else the column the spawn search chose ([`crate::spawn_search`]; the
/// origin on a v2 world). A pure query: reads no block. Where Satoshi's house
/// is placed from.
pub(crate) fn world_spawn_xz(
    world: &crate::world::World,
    biome_gen: &crate::biome::BiomeGenerator,
) -> (i32, i32) {
    if world.is_workshop || world.has_flat_floor() {
        (8, 8)
    } else {
        let col = crate::spawn_search::world_spawn_column(biome_gen);
        (col.x, col.z)
    }
}

/// The chunk column the world spawn is in (before the clear-ground search): the
/// origin's for a flat/Workshop or v2 world, else the dry column the spawn search chose.
pub(crate) fn world_spawn_chunk(
    world: &crate::world::World,
    biome_gen: &crate::biome::BiomeGenerator,
) -> (i32, i32) {
    if world.is_workshop || world.has_flat_floor() {
        (0, 0)
    } else {
        crate::spawn_search::world_spawn_column(biome_gen).chunk()
    }
}

/// The columns a lending host's streamer anchors for its dead joiners: each
/// one's spawn column (`dead_spawn_cols`), and, whenever there is one, the
/// world spawn's column too. A respawn whose own spawn is sea falls back to the
/// world spawn (`spawn_safety::safe_respawn_point`), and a lent world loads
/// nothing for it, so the ring it reads must already be there. Same anchor
/// radius ([`RESPAWN_ANCHOR_RADIUS`], one column: the spawn's 3x3).
pub(crate) fn respawn_anchor_columns(
    mut dead_spawn_cols: Vec<(i32, i32)>,
    spawn_chunk: (i32, i32),
) -> Vec<(i32, i32)> {
    if !dead_spawn_cols.is_empty() && !dead_spawn_cols.contains(&spawn_chunk) {
        dead_spawn_cols.push(spawn_chunk);
    }
    dead_spawn_cols
}

/// The nine chunk columns round the world spawn that [`world_spawn_point`]
/// reads (the +-6 block clear-ground search stays inside them). Generate these
/// before asking for the spawn. A flat/Workshop world and a v2 world: the 3x3
/// round the origin, as ever. A later generator: the 3x3 round the dry column
/// the spawn search chose.
pub(crate) fn spawn_pregen_columns(
    world: &crate::world::World,
    biome_gen: &crate::biome::BiomeGenerator,
) -> [(i32, i32); 9] {
    let (cx, cz) = world_spawn_chunk(world, biome_gen);
    let mut out = [(0, 0); 9];
    let mut i = 0;
    for dx in -1..=1 {
        for dz in -1..=1 {
            out[i] = (cx + dx, cz + dz);
            i += 1;
        }
    }
    out
}

/// Find a safe standing position near `(ox, oz)`: solid, walkable ground with
/// two clear cells above, never on tree canopy (leaves/logs) or in water.
/// Spirals outward from the origin column so a trunk or a lake sitting exactly
/// at the origin doesn't strand the player — we just step to the nearest clear
/// column. Returns `(x, feet_y, z)` in world coords. Owner inbox #9.
///
/// The spiral is block-radius 6, so it only steps off a trunk or a pond; the
/// choice of a dry region on a v3 world is [`crate::spawn_search`]'s.
fn find_surface_spawn(
    world: &crate::world::World,
    biome_gen: &crate::biome::BiomeGenerator,
    ox: i32,
    oz: i32,
) -> (i32, i32, i32) {
    if let Some(found) = find_clear_ground_near(world, biome_gen, ox, oz) {
        return found;
    }
    // Nothing clear within the spiral — drop in just above the column's real
    // loaded top (never inside terrain the estimate below misses) and let
    // physics settle. Only a column that is not loaded falls back to the
    // generator's estimate.
    if let Some(feet) = crate::spawn_safety::above_column_top(world, ox, oz) {
        return (ox, feet, oz);
    }
    let top = match biome_gen.generator() {
        crate::biome::Generator::V2 => biome_gen.terrain_height(ox, oz),
        _ => biome_gen.surface_y(ox, oz),
    };
    (ox, top.max(1) + 1, oz)
}

/// The spiral of [`find_surface_spawn`] without its fallback.
fn find_clear_ground_near(
    world: &crate::world::World,
    biome_gen: &crate::biome::BiomeGenerator,
    ox: i32,
    oz: i32,
) -> Option<(i32, i32, i32)> {
    const MAX_RING: i32 = 6;
    for ring in 0..=MAX_RING {
        for dz in -ring..=ring {
            for dx in -ring..=ring {
                // Perimeter of this ring only (inner rings already tried).
                if dx.abs().max(dz.abs()) != ring {
                    continue;
                }
                let (x, z) = (ox + dx, oz + dz);
                if let Some(feet_y) = ground_with_headroom(world, biome_gen, x, z) {
                    return Some((x, feet_y, z));
                }
            }
        }
    }
    None
}

/// Snap a spawn-preference position (`spawn_pref::resolve_spawn`, estimated
/// from the 2D height) onto real ground. On a v3 world the real top can sit up
/// to ~20 blocks off the estimate (rock above it, or a drop below), so the
/// player would start inside a mountain. Reads the world, so the 5x5 columns
/// round `pos` must be generated first. The exact column if it has ground with
/// headroom, else the nearest clear column within block-radius 6, else the
/// column's real top. A v2 world is returned unchanged (its height is exact and
/// its results are pinned).
pub(crate) fn snap_spawn_to_ground(
    world: &crate::world::World,
    biome_gen: &crate::biome::BiomeGenerator,
    pos: glam::Vec3,
) -> glam::Vec3 {
    if matches!(biome_gen.generator(), crate::biome::Generator::V2) {
        return pos;
    }
    let (x, z) = (pos.x.floor() as i32, pos.z.floor() as i32);
    let (sx, sy, sz) = find_surface_spawn(world, biome_gen, x, z);
    glam::Vec3::new(sx as f32 + 0.5, sy as f32, sz as f32 + 0.5)
}

/// Scan a single column for solid ground with two air cells above. Returns the
/// feet Y (one above the ground block) or `None` if the column is water-topped
/// or roofed (e.g. a tree trunk directly above the ground).
fn ground_with_headroom(
    world: &crate::world::World,
    biome_gen: &crate::biome::BiomeGenerator,
    x: i32,
    z: i32,
) -> Option<i32> {
    use crate::block;
    // Start clear of any canopy, then walk down to the first solid ground. A
    // later generator's real top (overhangs, cliffs) can sit well above its 2D
    // estimate, so it starts above that, with design §10's 32 of margin.
    let mut y = match biome_gen.generator() {
        crate::biome::Generator::V2 => biome_gen.terrain_height(x, z).max(0) + 24,
        _ => biome_gen.surface_y(x, z).max(biome_gen.terrain_height(x, z)).max(0) + 32,
    };
    while y > 1 {
        let b = world.get_block(x, y, z);
        let is_ground = b != block::AIR
            && b != block::WATER
            && !block::is_any_leaves(b)
            && !block::is_any_log_block(b);
        if is_ground {
            // Two strictly-air cells of head-room → a real standing spot.
            // Anything else above the ground (a trunk, a block) disqualifies
            // this column so we move to a neighbour instead of spawning inside it.
            if world.get_block(x, y + 1, z) == block::AIR
                && world.get_block(x, y + 2, z) == block::AIR
            {
                return Some(y + 1);
            }
            return None;
        }
        y -= 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biome::BiomeGenerator;
    use crate::block;

    /// Spec 02 §7.5 — drives the SAME world-side helpers `stream_chunks` calls
    /// (`columns_outside_anchors` → `unload_column_blocks`, then `load_column_blocks`
    /// on re-entry) for a player walking > rd+2 chunks away and back. Fails on
    /// the pre-fix wiring (drop on unload, regenerate on re-entry).
    #[test]
    fn stream_unload_and_reentry_keeps_an_edited_column() {
        let bg = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let mut world = crate::world::World::new();
        let mut loaded: ahash::AHashSet<(i32, i32)> = ahash::AHashSet::new();
        let rd = 2;
        // Player at column (0,0): load the render square.
        for cx in -rd..=rd {
            for cz in -rd..=rd {
                load_column_blocks(&mut world, cx, cz, &bg, true);
                loaded.insert((cx, cz));
            }
        }
        // Edit (1,1): place glass and dig a whole chunk (0..16 y) to air.
        world.place_player_block(20, 40, 20, block::GLASS);
        for x in 16..32 {
            for y in 16..32 {
                for z in 16..32 {
                    world.set_block(x, y, z, block::AIR);
                }
            }
        }
        // Walk > 200 blocks away: every column is out of range.
        let far = [StreamAnchor::square((20, 0), rd)];
        let gone = columns_outside_anchors(&loaded, &far, UNLOAD_HYSTERESIS);
        assert!(gone.contains(&(1, 1)));
        for &(cx, cz) in &gone {
            loaded.remove(&(cx, cz));
            unload_column_blocks(&mut world, cx, cz);
        }
        assert!(!world.has_chunk(1, 2, 1), "unloaded column leaves `chunks`");
        // Walk back: the stream load branch re-enters the column.
        let home = [StreamAnchor::square((0, 0), rd)];
        assert!(columns_outside_anchors(&loaded, &home, UNLOAD_HYSTERESIS).is_empty());
        for cx in -rd..=rd {
            for cz in -rd..=rd {
                if !loaded.contains(&(cx, cz)) {
                    load_column_blocks(&mut world, cx, cz, &bg, true);
                    loaded.insert((cx, cz));
                }
            }
        }
        assert_eq!(world.get_block(20, 40, 20), block::GLASS, "edit survives unload + re-entry");
        assert!(world.is_placed(20, 40, 20));
        assert!(
            (16..32).all(|y| world.get_block(20, y, 20) == block::AIR),
            "dug-out chunk must not be regenerated"
        );
    }

    /// `step_load`'s variant: a column already holding chunks (read from disk)
    /// is not generated over, but an evicted one is restored first.
    #[test]
    fn step_load_variant_restores_and_never_regens_present_columns() {
        let bg = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let mut world = crate::world::World::new();
        load_column_blocks(&mut world, 0, 0, &bg, false);
        world.set_block(3, 20, 3, block::AIR);
        world.set_block(3, 70, 3, block::GLASS);
        unload_column_blocks(&mut world, 0, 0);
        assert!(load_column_blocks(&mut world, 0, 0, &bg, false), "restored");
        assert_eq!(world.get_block(3, 70, 3), block::GLASS);
        assert_eq!(world.get_block(3, 20, 3), block::AIR);
    }

    fn set_of(cols: &[(i32, i32)]) -> ahash::AHashSet<(i32, i32)> {
        cols.iter().copied().collect()
    }

    /// Phase B1 — the shared streaming decision: nearest first, capped at the
    /// budget, deterministic on ties, `pending` counts the whole backlog.
    #[test]
    fn plan_loads_nearest_first_within_budget() {
        let loaded = set_of(&[(0, 0)]);
        let step = plan_stream_step(&[(0, 0)], &[(0, 0)], 1, 3, &loaded, |_, _| false);
        assert_eq!(step.pending, 8, "the 3x3 square minus the loaded centre");
        // The 4 edge neighbours (d²=1) beat the corners (d²=2); ties by (cx, cz).
        assert_eq!(step.load, vec![(-1, 0), (0, -1), (0, 1)]);
        assert_eq!(step.healed, 0);
        assert!(step.unload.is_empty());

        let all = plan_stream_step(&[(0, 0)], &[(0, 0)], 1, usize::MAX, &loaded, |_, _| false);
        assert_eq!(all.load.len(), 8);
        let ds: Vec<i32> = all.load.iter().map(|&(x, z)| x * x + z * z).collect();
        assert!(ds.windows(2).all(|w| w[0] <= w[1]), "nearest first: {ds:?}");
    }

    /// With every anchor as a distance reference, each anchor's own column
    /// (distance 0) loads before anything else — what keeps a server-simulated
    /// player standing on ground when several players need columns at once.
    #[test]
    fn plan_orders_by_the_nearest_reference_column() {
        let anchors = [(0, 0), (40, 0)];
        let step = plan_stream_step(&anchors, &anchors, 2, 2, &set_of(&[]), |_, _| false);
        assert_eq!(step.load, vec![(0, 0), (40, 0)], "both own columns first");
        // Ordering by player 0 alone (the client) puts the far anchor last.
        let p0 = plan_stream_step(&anchors, &[(0, 0)], 2, 50, &set_of(&[]), |_, _| false);
        assert_eq!(p0.pending, 50, "two disjoint 5x5 squares");
        assert_eq!(p0.load.last().map(|&(x, _)| x >= 38), Some(true));
    }

    /// The void self-heal: a loaded column the predicate flags is re-queued
    /// (and counted); an unflagged loaded one is left alone.
    #[test]
    fn plan_requeues_flagged_loaded_columns_as_healed() {
        let loaded = set_of(&[(0, 0), (1, 0)]);
        let step = plan_stream_step(&[(0, 0)], &[(0, 0)], 0, 4, &loaded, |cx, _| cx == 0);
        assert_eq!(step.load, vec![(0, 0)]);
        assert_eq!(step.healed, 1);
        assert_eq!(step.pending, 1);
    }

    /// Unload uses the radius plus `UNLOAD_HYSTERESIS`, against every anchor.
    #[test]
    fn plan_unloads_only_beyond_radius_plus_hysteresis_of_every_anchor() {
        let r = 3;
        let edge = r + UNLOAD_HYSTERESIS;
        let loaded = set_of(&[(edge, 0), (edge + 1, 0), (0, -(edge + 1)), (100, 100)]);
        let step = plan_stream_step(&[(0, 0), (100, 100)], &[(0, 0)], r, 0, &loaded, |_, _| false);
        let mut unload = step.unload.clone();
        unload.sort_unstable();
        assert_eq!(unload, vec![(0, -(edge + 1)), (edge + 1, 0)]);
        assert!(step.load.is_empty(), "a zero budget loads nothing");
    }

    /// Perf B2 — a round anchor loads the circle, not the square: the corners
    /// the fog hides are never generated.
    #[test]
    fn a_round_anchor_loads_a_circle() {
        let r = 4;
        let anchors = [StreamAnchor::round((0, 0), r)];
        let step = plan_stream_step_for(&anchors, &[(0, 0)], usize::MAX, &set_of(&[]), |_, _| false);
        let mut want = 0;
        for dx in -r..=r {
            for dz in -r..=r {
                let inside = dx * dx + dz * dz <= r * r;
                assert_eq!(step.load.contains(&(dx, dz)), inside, "({dx},{dz})");
                want += usize::from(inside);
            }
        }
        assert_eq!(step.pending, want);
        assert_eq!(want, 49, "radius 4: 49 columns, not the square's 81");
        // Nearest first still holds (the anchor's own column leads).
        assert_eq!(step.load[0], (0, 0));
        // The same anchor as a square is the old behaviour.
        let sq = [StreamAnchor::square((0, 0), r)];
        let step = plan_stream_step_for(&sq, &[(0, 0)], usize::MAX, &set_of(&[]), |_, _| false);
        assert_eq!(step.pending, 81);
    }

    /// Perf B2 — a round anchor's unload circle is 1.5 columns wider than its
    /// load circle: between the two a column is neither loaded nor let go, so
    /// the edge does not thrash. Table at r = 5 (load d² <= 25, unload
    /// d² > 6.5² = 42.25).
    #[test]
    fn a_round_anchor_unloads_one_and_a_half_columns_past_its_load_circle() {
        let r = 5;
        let anchors = [StreamAnchor::round((0, 0), r)];
        // (col, loads when absent, unloads when present)
        for ((cx, cz), loads, unloads) in [
            ((0, 0), true, false),
            ((5, 0), true, false),   // on the load circle
            ((6, 0), false, false),  // 36: hysteresis band, kept if present
            ((7, 0), false, true),   // 49 > 42.25
            ((3, 4), true, false),   // 25
            ((4, 4), false, false),  // 32: past load, within the band
            ((4, 5), false, false),  // 41 <= 42.25: kept
            ((5, 5), false, true),   // 50: the square's corner is gone
            ((6, 3), false, true),   // 45 > 42.25
            ((0, -6), false, false),
            ((0, -7), false, true),
        ] {
            let step = plan_stream_step_for(&anchors, &[(0, 0)], usize::MAX, &set_of(&[]), |_, _| false);
            assert_eq!(step.load.contains(&(cx, cz)), loads, "load ({cx},{cz})");
            let step = plan_stream_step_for(&anchors, &[(0, 0)], 0, &set_of(&[(cx, cz)]), |_, _| false);
            assert_eq!(step.unload.contains(&(cx, cz)), unloads, "unload ({cx},{cz})");
        }
    }

    /// Perf review S2 — the margin covers a diagonal step of the anchor: for
    /// every radius and all eight neighbouring anchor columns, a column the
    /// anchor wants is not let go by the neighbour (a margin of one column,
    /// shorter than sqrt(2), unloaded 2..8 columns per diagonal crossing).
    #[test]
    fn no_wanted_column_is_let_go_by_a_neighbouring_round_anchor() {
        for r in 1..=24 {
            let here = StreamAnchor::round((0, 0), r);
            for (sx, sz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let next = StreamAnchor::round((sx, sz), r);
                for cx in -r - 2..=r + 2 {
                    for cz in -r - 2..=r + 2 {
                        if here.wants(cx, cz) {
                            assert!(
                                !next.lets_go(cx, cz, 0),
                                "r {r}: column ({cx},{cz}) wanted at (0,0) is let go at ({sx},{sz})"
                            );
                        }
                    }
                }
            }
        }
    }

    /// Perf review S2 — pacing back and forth between two neighbouring anchor
    /// columns (over a column corner, or an edge) loads and unloads nothing
    /// after the first fill.
    #[test]
    fn pacing_over_a_column_corner_with_a_round_anchor_does_not_reload() {
        for r in [4, 5, 7, 10, 16] {
            for step in [(1, 1), (1, -1), (-1, 1), (1, 0), (0, 1)] {
                let mut loaded = set_of(&[]);
                let mut churn = 0;
                for i in 0..40 {
                    let pos = if i % 2 == 0 { (0, 0) } else { step };
                    let anchors = [StreamAnchor::round(pos, r)];
                    let step_plan = plan_stream_step_for(&anchors, &[pos], usize::MAX, &loaded, |_, _| false);
                    if i >= 2 {
                        // Both positions have been visited: nothing left to load.
                        churn += step_plan.load.len();
                    }
                    if i > 0 {
                        churn += step_plan.unload.len();
                    }
                    for c in &step_plan.load {
                        loaded.insert(*c);
                    }
                    for c in &step_plan.unload {
                        loaded.remove(c);
                    }
                }
                assert_eq!(churn, 0, "r {r}, step {step:?}: columns loaded or unloaded while pacing");
            }
        }
    }

    /// Perf B2 — only a client's OWN players are round: lent joiners' sim
    /// blocks and respawn rings stay square, and a joined client is square
    /// throughout (its pushed columns are the server's square).
    #[test]
    fn only_local_anchors_are_round_and_never_on_a_joined_client() {
        let host = (0, 0);
        let joiner = (50, 0);
        let spawn = (80, 0);
        let anchors = client_stream_anchors(&[host], 6, true, &[joiner], &[spawn]);
        assert!(
            anchors.contains(&StreamAnchor::round(host, round_load_columns(6))),
            "a round anchor loads the draw range's radius, rd + 1"
        );
        assert_eq!(round_load_columns(6), 7);
        assert!(anchors.contains(&StreamAnchor::square(joiner, LENT_JOINER_SIM_DISTANCE)));
        assert!(anchors.contains(&StreamAnchor::square(spawn, RESPAWN_ANCHOR_RADIUS)));
        let joined = client_stream_anchors(&[host], 6, false, &[], &[]);
        assert_eq!(joined, vec![StreamAnchor::square(host, 6)]);
        // A pushed corner column (7, 7) of a joined client's square (reach
        // 6 + UNLOAD_HYSTERESIS) is kept...
        let loaded = set_of(&[(7, 7), (6 + UNLOAD_HYSTERESIS + 1, 0)]);
        let step = plan_stream_step_for(&joined, &[host], 0, &loaded, |_, _| false);
        assert_eq!(step.unload, vec![(6 + UNLOAD_HYSTERESIS + 1, 0)]);
        // ...where the round one (radius 7, unload past 8.5) would have let it go.
        let step = plan_stream_step_for(&[StreamAnchor::round(host, round_load_columns(6))], &[host], 0, &loaded, |_, _| false);
        assert!(step.unload.contains(&(7, 7)));
    }

    /// D1 review fix 1 — each anchor keeps its OWN radius: a far anchor with a
    /// smaller radius loads and keeps only its own square, and a column inside
    /// any anchor's radius + hysteresis is never unloaded.
    #[test]
    fn plan_keeps_each_anchor_at_its_own_radius() {
        let anchors = [
            StreamAnchor::square((0, 0), 3),
            StreamAnchor::square((40, 0), 1),
        ];
        let all = set_of(&[]);
        let step = plan_stream_step_for(&anchors, &[(0, 0), (40, 0)], usize::MAX, &all, |_, _| false);
        assert_eq!(step.pending, 7 * 7 + 3 * 3, "a 7x7 and a 3x3 square");
        assert!(step.load.contains(&(41, 1)) && !step.load.contains(&(42, 0)));
        let small_edge = 1 + UNLOAD_HYSTERESIS;
        let loaded = set_of(&[(40 + small_edge, 0), (40 + small_edge + 1, 0), (3 + UNLOAD_HYSTERESIS, 0)]);
        let step = plan_stream_step_for(&anchors, &[(0, 0)], 0, &loaded, |_, _| false);
        assert_eq!(step.unload, vec![(40 + small_edge + 1, 0)]);
    }

    /// D1 review fix 1 — a LENDING host's streamer keeps a joiner's column
    /// however far the host walks: every joiner's server body is an anchor at
    /// the server's sim distance, beside the local players at the render
    /// distance. Without it (the pre-fix client, local players only) the
    /// joiner's column unloads under them.
    #[test]
    fn a_lending_hosts_stream_anchors_keep_a_far_joiners_column() {
        let rd = 4;
        let joiner = (0, 0);
        let host = (rd + UNLOAD_HYSTERESIS + 1, 0);
        let loaded = set_of(&[joiner, (1, 0), host]);
        // Negative control: the host's own anchors alone drop the joiner's column.
        let host_only = client_stream_anchors(&[host], rd, false, &[], &[]);
        let step = plan_stream_step_for(&host_only, &[host], 0, &loaded, |_, _| false);
        assert!(step.unload.contains(&joiner), "pre-fix: the joiner's column unloads");

        let anchors = client_stream_anchors(&[host], rd, false, &[joiner], &[]);
        assert!(anchors.contains(&StreamAnchor::square(host, rd)));
        assert!(anchors.contains(&StreamAnchor::square(joiner, LENT_JOINER_SIM_DISTANCE)));
        let step = plan_stream_step_for(&anchors, &[host, joiner], 0, &loaded, |_, _| false);
        assert!(step.unload.is_empty(), "nothing near the joiner unloads: {:?}", step.unload);
        // And a joiner standing in an unloaded column has it loaded first.
        let step = plan_stream_step_for(&anchors, &[host, joiner], 1, &set_of(&[host]), |_, _| false);
        assert_eq!(step.load, vec![joiner]);
    }

    /// Final review fix 1 — a dead joiner's spawn column is an anchor of ONE
    /// column's ring (its respawn needs only that ground to stand on), not the
    /// 17x17 sim-distance block a living joiner's body gets: so it loads, and
    /// stays, while host and body are both far from home.
    #[test]
    fn a_dead_joiners_spawn_column_anchors_at_a_one_column_ring() {
        let rd = 4;
        let (host, body, spawn) = ((100, 0), (60, 0), (0, 0));
        let anchors = client_stream_anchors(&[host], rd, false, &[body], &[spawn]);
        assert!(anchors.contains(&StreamAnchor::square(spawn, 1)), "{anchors:?}");
        assert!(anchors.contains(&StreamAnchor::square(body, LENT_JOINER_SIM_DISTANCE)));

        let loaded = set_of(&[host, body]);
        let step = plan_stream_step_for(&anchors, &[host, body, spawn], 64, &loaded, |_, _| false);
        for dx in -1..=1 {
            for dz in -1..=1 {
                assert!(step.load.contains(&(dx, dz)), "spawn 3x3 wanted: {:?}", step.load);
            }
        }
        assert!(!step.load.contains(&(2, 0)), "and no further: a ring of one");
        // Without it (no dead joiner) the spawn area is not wanted at all.
        let none = client_stream_anchors(&[host], rd, false, &[body], &[]);
        let step = plan_stream_step_for(&none, &[host, body], 64, &loaded, |_, _| false);
        assert!(!step.load.contains(&spawn));
    }

    /// `ColumnSims::stream_in` restores an evicted column (never generating
    /// over it), lights it and marks it loaded; `stream_out` evicts an edited
    /// column and drops a pristine one.
    #[test]
    fn column_sims_stream_in_and_out_round_trip_an_edited_column() {
        let bg = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let registry = crate::block::BlockRegistry::new();
        let mut world = crate::world::World::new();
        let mut loaded = ahash::AHashSet::new();
        let mut water = crate::water::WaterSystem::new();
        let mut lava = crate::lava::LavaSystem::new();
        let mut fire = crate::fire::FireSystem::new();
        let mut ecs = hecs::World::new();
        let mut sims = ColumnSims {
            world: &mut world,
            loaded: &mut loaded,
            registry: &registry,
            biome_gen: &bg,
            water: &mut water,
            lava: &mut lava,
            fire: &mut fire,
            ecs: &mut ecs,
            tick: 0,
        };
        sims.stream_in(0, 0);
        sims.stream_in(1, 0);
        assert!(sims.loaded.contains(&(0, 0)) && sims.loaded.contains(&(1, 0)));
        assert_eq!(sims.world.get_block(8, 0, 8), block::BEDROCK, "generated");
        assert!(!is_void_column(sims.world, 0, 0));
        // The light pass ran: the highest air cell inside a present chunk
        // (fresh chunks start dark) is open to the sky.
        let lit = (0..crate::world::WORLD_HEIGHT).rev().find(|&y| {
            sims.world.has_chunk(0, y / 16, 0) && sims.world.get_block(3, y, 3) == block::AIR
        });
        let y = lit.expect("an air cell inside a generated chunk");
        assert_eq!(sims.world.sky_light_at(3, y, 3), 15, "light pass ran (y {y})");
        sims.world.place_player_block(3, 90, 3, block::GLASS);

        sims.stream_out(0, 0);
        sims.stream_out(1, 0);
        assert!(sims.loaded.is_empty());
        assert!(sims.world.is_column_evicted(0, 0), "edited column kept");
        assert!(!sims.world.is_column_evicted(1, 0), "pristine column dropped");
        assert!(!sims.world.has_chunk(1, 0, 0));

        sims.stream_in(0, 0);
        assert!(!sims.world.is_column_evicted(0, 0), "restored to the live chunks");
        assert_eq!(sims.world.get_block(3, 90, 3), block::GLASS, "the edit survives");
    }

    /// Owns everything a [`ColumnSims`] borrows, for the B1-review tests.
    struct SimsFixture {
        bg: BiomeGenerator,
        registry: crate::block::BlockRegistry,
        world: crate::world::World,
        loaded: ahash::AHashSet<(i32, i32)>,
        water: crate::water::WaterSystem,
        lava: crate::lava::LavaSystem,
        fire: crate::fire::FireSystem,
        ecs: hecs::World,
    }

    impl SimsFixture {
        fn new() -> Self {
            Self {
                bg: BiomeGenerator::new(42, crate::biome::Generator::V2),
                registry: crate::block::BlockRegistry::new(),
                world: crate::world::World::new(),
                loaded: ahash::AHashSet::new(),
                water: crate::water::WaterSystem::new(),
                lava: crate::lava::LavaSystem::new(),
                fire: crate::fire::FireSystem::new(),
                ecs: hecs::World::new(),
            }
        }

        fn sims(&mut self) -> ColumnSims<'_> {
            ColumnSims {
                world: &mut self.world,
                loaded: &mut self.loaded,
                registry: &self.registry,
                biome_gen: &self.bg,
                water: &mut self.water,
                lava: &mut self.lava,
                fire: &mut self.fire,
                ecs: &mut self.ecs,
                tick: 0,
            }
        }
    }

    #[test]
    fn live_deltas_update_the_joiners_bucket_ray_without_starting_a_second_spread() {
        use crate::block::{AIR, LAVA, STONE, WATER};
        use crate::fluids::{falling_meta, flow_meta};
        use crate::protocol::BlockChange;

        let mut fx = SimsFixture::new();
        fx.world.set_block(5, 3, 5, STONE);
        for (id, meta, target) in [
            (WATER, 0, WATER),
            (WATER, flow_meta(1), STONE),
            (WATER, 0, WATER),
            (LAVA, 0, LAVA),
            (LAVA, falling_meta(), STONE),
            (LAVA, 0, LAVA),
            (AIR, 0, STONE),
        ] {
            let old = fx.world.get_block(5, 4, 5);
            let bc = BlockChange::with_meta(5, 4, 5, id, meta);
            assert!(apply_joined_change(&mut fx.world, &mut fx.water, &mut fx.lava, old, &bc));
            assert_eq!(fx.water.is_source(5, 4, 5), target == WATER);
            assert_eq!(fx.lava.is_source(5, 4, 5), target == LAVA);
            let hit = crate::raycast::cast_aim_ray(
                true, glam::Vec3::new(5.5, 7.5, 5.5), glam::Vec3::NEG_Y, 6.0, &fx.world, &fx.registry,
                |b, [x, y, z]| if b == WATER { fx.water.is_source(x, y, z) } else { fx.lava.is_source(x, y, z) },
            ).expect("the pond floor or a source");
            assert_eq!(hit.block, target);
        }
        for (_, spread, retract) in [fx.water.digest_view(), fx.lava.digest_view()] {
            assert!(spread.is_empty() && retract.is_empty());
        }
    }

    /// Phase B1 review (MED-HIGH) — a fluid on a loaded column's edge never
    /// flows into a column that was never loaded. `set_block` there conjured a
    /// chunk, `generate_column` skips a non-empty chunk, so when the column
    /// streamed in that slice had no bedrock or stone (and a save kept it).
    #[test]
    fn fluids_never_flow_into_a_never_loaded_column() {
        let mut fx = SimsFixture::new();
        fx.sims().stream_in(0, 0);
        // A lava and a water source on (0, 0)'s east edge, floored, beside
        // the never-loaded column (1, 0).
        let lava_at = (15, 6, 4);
        let water_at = (15, 6, 12);
        for (p, fluid) in [(lava_at, block::LAVA), (water_at, block::WATER)] {
            fx.world.set_block(p.0, p.1 - 1, p.2, block::STONE);
            fx.world.set_block(p.0, p.1, p.2, fluid);
        }
        fx.lava.add_source(lava_at.0, lava_at.1, lava_at.2);
        fx.water.add_source(water_at.0, water_at.1, water_at.2);
        for _ in 0..60 {
            fx.water.tick_spread(&mut fx.world);
            fx.lava.tick_spread(&mut fx.world);
        }
        // (Block light from cave lava may leave empty, light-only chunks
        // there; `generate_column` refills those. No block was written.)
        assert!(
            (0..=MAX_CHUNK_Y).all(|cy| fx.world.get_chunk(1, cy, 0).is_none_or(|c| c.is_empty())),
            "no block was written into the never-loaded column"
        );

        fx.sims().stream_in(1, 0);
        for x in 16..32 {
            for z in 0..16 {
                assert_eq!(fx.world.get_block(x, 0, z), block::BEDROCK, "bedrock at ({x}, 0, {z})");
            }
        }
    }

    /// Phase B1 review (LOW-MED) — streaming a column out forgets its water
    /// and lava sources (water registers every water block, so an ocean world
    /// grew the sets without bound); streaming it back in re-registers them.
    #[test]
    fn stream_out_forgets_a_columns_fluid_sources_and_stream_in_restores_them() {
        let mut fx = SimsFixture::new();
        fx.sims().stream_in(0, 0);
        fx.sims().stream_in(1, 0);
        let water_at = (3, 90, 3);
        let lava_at = (5, 90, 5);
        let kept_at = (20, 90, 3); // column (1, 0) stays loaded
        fx.world.place_player_block(water_at.0, water_at.1, water_at.2, block::WATER);
        fx.world.place_player_block(lava_at.0, lava_at.1, lava_at.2, block::LAVA);
        fx.world.place_player_block(kept_at.0, kept_at.1, kept_at.2, block::WATER);
        fx.water.add_source(water_at.0, water_at.1, water_at.2);
        fx.lava.add_source(lava_at.0, lava_at.1, lava_at.2);
        fx.water.add_source(kept_at.0, kept_at.1, kept_at.2);

        fx.sims().stream_out(0, 0);
        assert!(!fx.water.is_source(water_at.0, water_at.1, water_at.2), "water source forgotten");
        assert!(!fx.lava.is_source(lava_at.0, lava_at.1, lava_at.2), "lava source forgotten");
        assert!(fx.water.is_source(kept_at.0, kept_at.1, kept_at.2), "a loaded column's source stays");

        fx.sims().stream_in(0, 0);
        assert!(fx.water.is_source(water_at.0, water_at.1, water_at.2), "re-registered on stream-in");
        assert!(fx.lava.is_source(lava_at.0, lava_at.1, lava_at.2), "re-registered on stream-in");
    }

    /// Forgetting an unloaded column's sources must not drain the flow they
    /// feed across the border: a retract next door that walks into the
    /// unloaded column assumes the flow there is fed (it cannot see).
    #[test]
    fn a_retract_does_not_drain_flow_fed_from_an_unloaded_column() {
        let mut fx = SimsFixture::new();
        fx.sims().stream_in(0, 0);
        fx.sims().stream_in(1, 0);
        for x in 10..=17 {
            for z in 2..=7 {
                fx.world.place_player_block(x, 89, z, block::STONE);
            }
        }
        let fed_from = (16, 90, 4); // column (1, 0)
        let local = (14, 90, 6); // column (0, 0)
        for p in [fed_from, local] {
            fx.world.place_player_block(p.0, p.1, p.2, block::WATER);
            fx.water.add_source(p.0, p.1, p.2);
        }
        for _ in 0..80 {
            fx.water.tick_spread(&mut fx.world);
        }
        assert_eq!(fx.world.get_block(14, 90, 5), block::WATER, "fixture: the floor is flooded");

        fx.sims().stream_out(1, 0); // edited: evicted, its source forgotten
        fx.world.set_block(local.0, local.1, local.2, block::AIR);
        fx.water.remove_source(local.0, local.1, local.2);
        for _ in 0..10 {
            fx.water.tick_retract(&mut fx.world);
        }
        assert_eq!(
            fx.world.get_block(14, 90, 5),
            block::WATER,
            "flow within reach of the unloaded column's source is kept"
        );
    }

    /// Column (0, 0) streamed in, with a player-placed stone floor at y = 89
    /// over all of it and air above, so a fluid poured on it stays inside the
    /// column and the column is kept (edited) when it streams out.
    fn fluid_floor() -> SimsFixture {
        let mut fx = SimsFixture::new();
        fx.sims().stream_in(0, 0);
        for x in 0..16 {
            for z in 0..16 {
                fx.world.place_player_block(x, 89, z, block::STONE);
                for y in 90..=96 {
                    if fx.world.get_block(x, y, z) != block::AIR {
                        fx.world.set_block(x, y, z, block::AIR);
                    }
                }
            }
        }
        fx
    }

    /// Every `fluid` cell of column (0, 0) between y = 80 and 100, sorted.
    fn fluid_cells(world: &crate::world::World, fluid: block::BlockId) -> Vec<(i32, i32, i32)> {
        let mut cells = Vec::new();
        for x in 0..16 {
            for z in 0..16 {
                for y in 80..=100 {
                    if world.get_block(x, y, z) == fluid {
                        cells.push((x, y, z));
                    }
                }
            }
        }
        cells
    }

    /// Both fluid sims, as the client and server tick them.
    fn run_fluids(fx: &mut SimsFixture, ticks: usize) {
        for _ in 0..ticks {
            let water_dirty = fx.water.tick_spread(&mut fx.world);
            crate::fluids::reconcile_frozen_lava_sources(&mut fx.lava, &fx.world, &water_dirty);
            fx.water.tick_retract(&mut fx.world);
            fx.lava.tick_spread(&mut fx.world);
            fx.lava.tick_retract(&mut fx.world);
        }
    }

    /// Walk away and back: column (0, 0) streams out (evicted: it was edited)
    /// and in again, re-registering its fluids as a world open does.
    fn reload(fx: &mut SimsFixture) {
        fx.sims().stream_out(0, 0);
        fx.sims().stream_in(0, 0);
    }

    /// Dig the block at `p` as a player does: AIR, and both fluid sims told.
    fn dig(fx: &mut SimsFixture, p: (i32, i32, i32)) {
        let old = fx.world.get_block(p.0, p.1, p.2);
        fx.world.set_block(p.0, p.1, p.2, block::AIR);
        crate::fluids::notify_block_edit(&mut fx.water, &mut fx.lava, &fx.world, p.0, p.1, p.2, old, block::AIR);
    }

    /// Review 2026-11-09 — a poured water sheet is flow, not sources, after its
    /// column streams out and in. Opening the seventh cell lets water in,
    /// but a dig cannot extend the reach of the source. Taking the
    /// source drains the whole sheet. Registration used to make every water
    /// cell a source, so the sheet never drained and every edge re-spread 7.
    #[test]
    fn a_poured_water_sheet_stays_flow_across_a_reload_and_drains() {
        let mut fx = fluid_floor();
        // A wall beside where the +x rim will stop, to dig after the reload.
        fx.world.place_player_block(15, 90, 7, block::STONE);
        let src = (7, 90, 7);
        fx.world.place_player_block(src.0, src.1, src.2, block::WATER);
        fx.water.add_source(src.0, src.1, src.2);
        run_fluids(&mut fx, 64);
        assert_eq!(fx.world.get_block(14, 90, 7), block::WATER, "fixture: the sheet reached its rim");
        assert_eq!(fluid_cells(&fx.world, block::WATER).len(), 113, "fixture: a 7-block diamond");

        reload(&mut fx);
        assert!(fx.water.is_source(src.0, src.1, src.2), "the poured source is still a source");
        assert!(!fx.water.is_source(14, 90, 7), "the rim is flow");
        assert!(!fx.water.is_source(8, 90, 7), "the cell beside the source is flow");

        let sheet = fluid_cells(&fx.world, block::WATER);
        for p in [(15, 90, 7), (14, 90, 6), (14, 90, 8), (14, 91, 7)] {
            fx.world.place_player_block(p.0, p.1, p.2, block::STONE);
            dig(&mut fx, p);
            run_fluids(&mut fx, 64);
            assert_eq!(fluid_cells(&fx.world, block::WATER), sheet, "dig at {p:?} extended the rim");
        }
        reload(&mut fx);
        run_fluids(&mut fx, 64);
        assert_eq!(fluid_cells(&fx.world, block::WATER), sheet);

        dig(&mut fx, src);
        run_fluids(&mut fx, 64);
        assert_eq!(fluid_cells(&fx.world, block::WATER), Vec::new(), "the whole sheet drained");
    }

    #[test]
    fn digging_opens_the_seventh_cell_after_reload_but_never_an_eighth() {
        let mut fx = fluid_floor();
        let src = (7, 90, 7);
        fx.world.place_player_block(14, 90, 7, block::STONE);
        fx.world.place_player_block(src.0, src.1, src.2, block::WATER);
        fx.water.add_source(src.0, src.1, src.2);
        run_fluids(&mut fx, 64);
        assert_eq!(fluid_cells(&fx.world, block::WATER).len(), 112);
        reload(&mut fx);
        dig(&mut fx, (14, 90, 7));
        run_fluids(&mut fx, 64);
        assert_eq!(fx.world.get_block(14, 90, 7), block::WATER);
        assert_eq!(crate::water::level_at(&fx.world, 14, 90, 7), 7);
        assert_eq!(fx.world.get_block(15, 90, 7), block::AIR);
        dig(&mut fx, src);
        run_fluids(&mut fx, 64);
        assert!(fluid_cells(&fx.world, block::WATER).is_empty());
    }

    /// A poured waterfall (a source on a ledge, falling three blocks and
    /// spreading below): after a reload the falling cells are flow too, so
    /// taking the source leaves exactly what it leaves without the reload.
    #[test]
    fn a_poured_waterfall_drains_the_same_after_a_reload() {
        let run = |with_reload: bool| {
            let mut fx = fluid_floor();
            fx.world.place_player_block(7, 92, 7, block::STONE); // the ledge
            let src = (7, 93, 7);
            fx.world.place_player_block(src.0, src.1, src.2, block::WATER);
            fx.water.add_source(src.0, src.1, src.2);
            run_fluids(&mut fx, 96);
            assert_eq!(fx.world.get_block(8, 91, 7), block::WATER, "fixture: the water fell past the ledge");
            if with_reload {
                reload(&mut fx);
                assert!(!fx.water.is_source(8, 91, 7), "a falling cell is flow");
                assert!(!fx.water.is_source(8, 90, 7), "so is the cell it landed in");
            }
            dig(&mut fx, src);
            run_fluids(&mut fx, 96);
            fluid_cells(&fx.world, block::WATER)
        };
        let kept = run(false);
        assert_eq!(run(true), kept, "a reload changed what the waterfall leaves");
    }

    /// Review 2026-11-09 — poured lava keeps its extent however often its
    /// column streams out and in. Registration used to make every lava cell a
    /// source and wake the ones beside air, so the rim crept 3 blocks a time.
    #[test]
    fn poured_lava_keeps_its_extent_across_reloads() {
        let mut fx = fluid_floor();
        let src = (7, 90, 7);
        fx.world.place_player_block(src.0, src.1, src.2, block::LAVA);
        fx.lava.add_source(src.0, src.1, src.2);
        run_fluids(&mut fx, 300);
        let extent = fluid_cells(&fx.world, block::LAVA);
        assert_eq!(extent.len(), 25, "fixture: a 3-block diamond");
        for n in 0..3 {
            reload(&mut fx);
            run_fluids(&mut fx, 300);
            assert_eq!(fluid_cells(&fx.world, block::LAVA), extent, "reload {n} moved the lava");
        }
        dig(&mut fx, src);
        run_fluids(&mut fx, 300);
        assert_eq!(fluid_cells(&fx.world, block::LAVA), Vec::new(), "taking the source drains it all");
    }

    /// A natural (meta-free, never registered) pool flows from its rim on
    /// the first load that registers it, exactly once: later loads leave it.
    #[test]
    fn a_natural_lava_pool_flows_once_and_then_keeps_its_extent() {
        let mut fx = fluid_floor();
        let pool = [(7, 90, 7), (8, 90, 7), (7, 90, 8), (8, 90, 8)];
        for p in pool {
            fx.world.set_block(p.0, p.1, p.2, block::LAVA);
        }
        reload(&mut fx);
        run_fluids(&mut fx, 300);
        let extent = fluid_cells(&fx.world, block::LAVA);
        assert!(extent.len() > pool.len(), "the rim flowed on its first load");
        assert_eq!(fx.world.get_block(11, 90, 7), block::LAVA, "3 blocks out from the rim");
        assert_eq!(fx.world.get_block(12, 90, 7), block::AIR, "and no further");
        for n in 0..3 {
            reload(&mut fx);
            run_fluids(&mut fx, 300);
            assert_eq!(fluid_cells(&fx.world, block::LAVA), extent, "reload {n} moved the lava");
        }
    }

    /// A lava source over a one-wide shaft only falls (the sim flows down
    /// first and spreads sideways only when it cannot): a reload must not wake
    /// it to spread over the open floor beside it either.
    #[test]
    fn lava_over_a_shaft_does_not_spread_sideways_after_a_reload() {
        let mut fx = fluid_floor();
        fx.world.place_player_block(7, 84, 7, block::STONE);
        for y in 85..=89 {
            for (x, z) in [(6, 7), (8, 7), (7, 6), (7, 8)] {
                fx.world.place_player_block(x, y, z, block::STONE);
            }
            fx.world.set_block(7, y, 7, block::AIR);
        }
        let src = (7, 90, 7);
        fx.world.place_player_block(src.0, src.1, src.2, block::LAVA);
        fx.lava.add_source(src.0, src.1, src.2);
        run_fluids(&mut fx, 300);
        let extent = fluid_cells(&fx.world, block::LAVA);
        assert_eq!(extent.len(), 6, "fixture: the source and its five-block fall");
        for n in 0..3 {
            reload(&mut fx);
            run_fluids(&mut fx, 300);
            assert_eq!(fluid_cells(&fx.world, block::LAVA), extent, "reload {n} moved the lava");
        }
    }

    /// Phase B1 review (LOW) — a night-spawned hostile in a column that
    /// streams out is despawned (it is never saved, and frozen there it held a
    /// slot of the hostile cap forever); a hideout's brigand (its hideout
    /// counts it) and a tamed pet stay, frozen until the column returns.
    #[test]
    fn stream_out_reclaims_night_spawns_but_keeps_hideout_brigands_and_pets() {
        use crate::entity::{spawn_mob, NightSpawn, Position};
        use crate::mob::MobType;
        let mut fx = SimsFixture::new();
        fx.sims().stream_in(0, 0);
        let at = glam::Vec3::new(8.5, 90.0, 8.5);
        let night = spawn_mob(&mut fx.ecs, MobType::Brigand, at);
        fx.ecs.insert_one(night, NightSpawn).unwrap();
        let guard = spawn_mob(&mut fx.ecs, MobType::Brigand, at);
        fx.ecs
            .insert_one(guard, crate::brigand::HomeHideout { anchor: [8, 80, 8] })
            .unwrap();
        let wolf = spawn_mob(&mut fx.ecs, MobType::Wolf, at);

        fx.sims().stream_out(0, 0);
        assert!(!fx.ecs.contains(night), "the night spawn is reclaimed");
        assert!(fx.ecs.contains(guard), "the hideout brigand stays");
        assert!(fx.ecs.contains(wolf), "a non-scattered mob stays");
        assert_eq!(fx.ecs.get::<&Position>(guard).unwrap().0, at, "untouched");
    }

    /// Phase B1 review (MED) — a client applies a server block change only to
    /// a column it holds: a loaded one, or an evicted one (the write goes
    /// through to the store). Anywhere else `set_block` would conjure a stray
    /// chunk that the client's own generation later skips (a 16³ hole).
    #[test]
    fn a_remote_change_lands_only_in_a_loaded_or_evicted_column() {
        let mut fx = SimsFixture::new();
        fx.sims().stream_in(0, 0);
        fx.sims().stream_in(2, 0);
        fx.world.place_player_block(40, 90, 4, block::GLASS);
        fx.sims().stream_out(2, 0); // edited: kept in the evicted store
        assert!(remote_change_is_loaded(&fx.loaded, &fx.world, 3, 4), "loaded");
        assert!(remote_change_is_loaded(&fx.loaded, &fx.world, 40, 4), "evicted: write-through");
        assert!(!remote_change_is_loaded(&fx.loaded, &fx.world, 20, 4), "never loaded");
        assert!(!remote_change_is_loaded(&fx.loaded, &fx.world, -1, 4), "never loaded (west)");
    }

    /// The LAN host's world is the save of record, so a server change for a
    /// column its client has not loaded (a joiner's edit near spawn while the
    /// host is away) is kept, not dropped: the column is generated, the change
    /// applied, and the column evicted. It streams back in whole — bedrock
    /// and the edit.
    #[test]
    fn a_hosts_remote_change_in_an_unloaded_column_is_kept_whole() {
        let mut fx = SimsFixture::new();
        let bc = crate::protocol::BlockChange::with_meta(20, 90, 4, block::GLASS, 0);
        apply_remote_change_to_unloaded_column(&mut fx.world, &fx.bg, &bc);
        assert!(fx.world.is_column_evicted(1, 0), "kept in the evicted store");
        assert!(!(0..=MAX_CHUNK_Y).any(|cy| fx.world.has_chunk(1, cy, 0)), "no stray live chunk");

        fx.sims().stream_in(1, 0);
        assert_eq!(fx.world.get_block(20, 90, 4), block::GLASS, "the change is there");
        for x in 16..32 {
            for z in 0..16 {
                assert_eq!(fx.world.get_block(x, 0, z), block::BEDROCK, "bedrock at ({x}, 0, {z})");
            }
        }

        // A change that matches world-gen keeps nothing.
        let mut fx = SimsFixture::new();
        let same = crate::protocol::BlockChange::with_meta(40, 0, 4, block::BEDROCK, 0);
        apply_remote_change_to_unloaded_column(&mut fx.world, &fx.bg, &same);
        assert!(!fx.world.is_column_evicted(2, 0), "a pristine column is dropped again");
        assert!(!(0..=MAX_CHUNK_Y).any(|cy| fx.world.has_chunk(2, cy, 0)));
    }

    #[test]
    fn fresh_setup_never_runs_on_a_preloaded_resume() {
        // begin_load's FRESH branch (spawn placement + one-time kits) must be
        // driven by explicit entry intent, not inferred from the synchronous
        // load result — on WASM `save::load_world` is a stub that ALWAYS fails,
        // so a PWA resume (players already restored by the game_loop poll
        // branch) fell into FRESH and had its position reset + Workshop/Test-Lab
        // kit re-dumped on every reload. Spec:
        // docs/superpowers/specs/2026-06-22-begin-load-wasm-resume-position-fix-spec.md
        //
        // Native new world: sync load fails, nothing preloaded → FRESH wanted.
        assert!(fresh_setup_wanted(false, false));
        // Native/WASM resume where the sync load succeeded → SAVE branch, no FRESH.
        assert!(!fresh_setup_wanted(true, false));
        // WASM resume: sync load fails but game_loop pre-restored → NO FRESH.
        assert!(!fresh_setup_wanted(false, true));
        // Degenerate (load succeeded AND preloaded) → still no FRESH.
        assert!(!fresh_setup_wanted(true, true));
    }

    #[test]
    fn spawn_avoids_tree_canopy_and_lands_on_ground() {
        // #9 — the old scan stopped at the first non-AIR walking down from
        // y=80, so on a tree column it landed on the leaves. find_surface_spawn
        // must skip leaves/logs/water, require air head-room, and step off the
        // origin column when a trunk sits there.
        let bg = BiomeGenerator::new(42, crate::biome::Generator::V2);
        let mut world = crate::world::World::new();
        let base = bg.terrain_height(0, 0);
        // Grass platform around the origin (built relative to the generator's
        // own terrain height so the down-scan always reaches it).
        for x in -3..=3 {
            for z in -3..=3 {
                world.set_block(x, base, z, block::GRASS);
                world.set_block(x, base - 1, z, block::DIRT);
            }
        }
        // A tree at the exact origin column: trunk + canopy above the grass.
        world.set_block(0, base + 1, 0, block::OAK_LOG);
        world.set_block(0, base + 2, 0, block::OAK_LOG);
        world.set_block(0, base + 3, 0, block::OAK_LEAVES);
        world.set_block(0, base + 4, 0, block::OAK_LEAVES);

        let (sx, sy, sz) = find_surface_spawn(&world, &bg, 0, 0);
        // Feet rest on solid ground...
        let ground = world.get_block(sx, sy - 1, sz);
        assert!(
            ground == block::GRASS || ground == block::DIRT,
            "feet must rest on solid ground, got {ground} at ({sx},{sy},{sz})"
        );
        // ...the feet cell itself is clear (not inside a trunk or canopy)...
        assert_eq!(world.get_block(sx, sy, sz), block::AIR, "feet cell must be air");
        // ...and we stepped off the origin trunk column.
        assert!(!(sx == 0 && sz == 0), "must not spawn in the origin trunk column");
    }
}
