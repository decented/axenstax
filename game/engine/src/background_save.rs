//! The client's five-minute autosave and the dedicated server's periodic save,
//! each written on a thread of its own (Spec 02 §8.4).
//!
//! In one call, with no tick inside it, the game thread takes the whole moment:
//! a copy of the sections, `world.dat`, the metadata and the joiners' records
//! ([`take`]). A thread then writes that moment as every later save is written
//! ([`Job::write`]), and the game thread does the bookkeeping once it is over
//! ([`Done::tell`]). Only one save runs at a time, so each copy is taken knowing
//! every file the save before it wrote.
//!
//! An item is therefore never both in a bag and back in the world, or in
//! neither: bag and world come from one moment, and the undo journal lands that
//! moment whole or not at all.
//!
//! Manual saves, Save and Quit, a server's last save, its Keep checkpoint and
//! a change to the Library's shelf still save on the thread that asks.

use crate::{
    joiner_stage::{self, Row},
    save, save_busy,
    save_transaction::{self, Target},
    server::GameServer,
    world::World,
    world_exit::LiveParts,
};
use std::{
    io,
    path::PathBuf,
    thread::{Builder, JoinHandle},
};

/// The most sections a save shares with the world. Only one that changes while the
/// save runs is copied, at 12.8 KB; were every one to change, about 420 MB. A larger
/// world is saved on the game thread. Beside its sections a save holds `world.dat`
/// (at most 64 MiB) and, on a host, at most 256 joiner records of 64 KiB, twice.
pub(crate) const MOST_SECTIONS: usize = 32_768;

/// One whole moment of the world, ready to write.
pub(crate) struct Job {
    root: PathBuf,
    target: Target,
    /// `world.dat`, checked against the size guard.
    encoded: Vec<u8>,
    /// The client's saves write it. The server's leave it alone.
    meta: Option<save::WorldMeta>,
    /// Sections only (`World::save_copy`), and a server's exhibits.
    world: World,
    /// `None` when nobody can join, so there is no stage to publish.
    rows: Option<Vec<Row>>,
}

/// Take this moment. `Ok(None)`: too many sections to copy. Nothing on the disk
/// has changed, except that an earlier save's joiner records have been settled.
pub(crate) fn take(
    name: &str,
    world: &World,
    players: &[crate::player_slot::PlayerSlot],
    seed: u32,
    parts: &LiveParts,
    server: Option<&GameServer>,
) -> Result<Option<Job>, String> {
    #[cfg(test)]
    let copying = save_transaction::rehearsal_timing::span("copy sections");
    let Some(copy) = world.save_copy(save::ChunksToWrite::ChangedColumns, most_sections()) else { return Ok(None) };
    #[cfg(test)]
    drop(copying);
    #[cfg(test)]
    let _record = save_transaction::rehearsal_timing::span("make the record ready");
    let ready = save::ready_autosave(
        name,
        world,
        players,
        seed,
        &parts.carts,
        &parts.pets,
        parts.quest_world.as_ref(),
        Some(&parts.clock),
        &mut |path, bytes| {
            if let Some(server) = server {
                server.stored_records.note_joiner(path, bytes);
            }
        },
    )?;
    let rows = server.map(GameServer::joiner_rows).transpose()?;
    let save::ReadyAutosave { root, encoded, meta } = ready;
    Ok(Some(Job { root, target: Target::Autosave, encoded, meta: Some(meta), world: copy, rows }))
}

/// What the save thread hands back.
pub(crate) struct Done {
    /// The size of the `world.dat` that landed, joiners' records and all.
    pub(crate) saved: Result<u64, String>,
    rows: Vec<Row>,
    /// Each joiner record that reached `joiners/`, whether or not the save did.
    published: Vec<(PathBuf, Vec<u8>)>,
    #[cfg(test)]
    pub(crate) stages: Vec<serde_json::Value>,
}

impl Done {
    fn failed(why: &str) -> Self {
        Self {
            saved: Err(why.to_owned()),
            rows: Vec::new(),
            published: Vec::new(),
            #[cfg(test)]
            stages: Vec::new(),
        }
    }

    /// Tell the server what reached the disk. A departed player is let go only
    /// when the save landed, and only if their record is still the one it wrote.
    pub(crate) fn tell(&self, server: &GameServer) {
        for (path, bytes) in &self.published {
            server.stored_records.note_joiner(path, bytes);
        }
        if self.saved.is_ok() {
            server.departures_saved(&self.rows);
        }
    }
}

impl Job {
    /// Write it, as `GameServer::save_with_joiners` does for a save on the game
    /// thread. Every path comes from the job.
    fn write(self) -> Done {
        let Self { root, target, encoded, meta, world, rows } = self;
        let root = &root;
        let committed = save_transaction::write(
            root,
            target,
            &world,
            &encoded,
            meta.as_ref(),
            &mut |encoded| match &rows {
                Some(rows) if !rows.is_empty() => joiner_stage::stage(root, rows, encoded),
                _ => Ok(()),
            },
        );
        if target == Target::Dedicated && committed.is_ok() {
            crate::server::write_exhibits(root, &world);
        }
        drop(world);
        let mut published = Vec::new();
        let settled = if rows.is_some() {
            joiner_stage::settle(root, joiner_stage::Commit::Either, &mut |path, bytes| {
                published.push((path.to_owned(), bytes.to_owned()));
            })
        } else {
            Ok(())
        };
        let saved = committed.and(settled).map(|()| encoded.len() as u64);
        if saved.is_ok() && target == Target::Autosave {
            log::info!("Autosaved {}", root.display());
        }
        Done {
            saved,
            rows: rows.unwrap_or_default(),
            published,
            #[cfg(test)]
            stages: Vec::new(),
        }
    }
}

/// A save under way. Dropping it waits for the save, so nothing that outlives
/// this value (the world's session lock above all) is let go too early.
pub(crate) struct Running {
    dir: PathBuf,
    worker: Option<JoinHandle<Done>>,
}

impl Running {
    pub(crate) fn start(job: Job) -> Result<Self, String> {
        let dir = job.root.clone();
        // Before the thread starts. If it can't, the mark is dropped with the work.
        let busy = save_busy::mark(&dir);
        #[cfg(test)]
        let write = tests::on_the_save_thread(job);
        #[cfg(not(test))]
        let write = move || job.write();
        match spawn(move || busy.run(write)) {
            Ok(worker) => Ok(Self { dir, worker: Some(worker) }),
            Err(why) => Err(format!("the save could not be started ({why})")),
        }
    }

    pub(crate) fn is_over(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Wait for the save, and have its result.
    pub(crate) fn finish(mut self) -> Done {
        self.join()
    }

    fn join(&mut self) -> Done {
        #[cfg(test)]
        save_busy::tests::note_waiting(&self.dir);
        // A thread that died leaves its journal, which the next save or open undoes.
        self.worker
            .take()
            .and_then(|worker| worker.join().ok())
            .unwrap_or_else(|| Done::failed("the save stopped partway"))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if self.worker.is_some()
            && let Err(why) = self.join().saved
        {
            log::error!("{}: the last autosave failed: {why}", self.dir.display());
        }
    }
}

fn spawn(work: impl FnOnce() -> Done + Send + 'static) -> io::Result<JoinHandle<Done>> {
    #[cfg(test)]
    if tests::REFUSE_THREAD.get() {
        return Err(io::Error::other("no more threads (test)"));
    }
    Builder::new().name("world-save".into()).spawn(work)
}

fn most_sections() -> usize {
    #[cfg(test)]
    if let Some(most) = tests::MOST.get() {
        return most;
    }
    MOST_SECTIONS
}

impl crate::GameState {
    /// Take this moment and start writing it. `Ok(false)`: the world is too large
    /// to copy, so the caller saves it here. Nothing is taken while a save runs.
    pub(crate) fn start_background_save(&mut self) -> Result<bool, String> {
        if self.background_save_running() {
            return Ok(true);
        }
        #[cfg(test)]
        let _taken = save_transaction::rehearsal_timing::span("take the world's moment");
        let parts = self.live_parts()?;
        let server = self.hosted_server.as_ref().map(|host| &host.server);
        let Some(job) = take(&self.world_name, &self.world, &self.players, self.biome_gen.seed, &parts, server)? else {
            return Ok(false);
        };
        self.background_save = Some(Running::start(job)?);
        Ok(true)
    }

    /// Is an autosave still being written? One that is over is settled first.
    pub(crate) fn background_save_running(&mut self) -> bool {
        self.poll_background_save();
        self.background_save.is_some()
    }

    /// Every frame, in every mode: settle an autosave that is over.
    pub(crate) fn poll_background_save(&mut self) {
        if self.background_save.as_ref().is_some_and(Running::is_over) {
            self.finish_background_save();
        }
    }

    /// Wait for an autosave under way and settle it. First thing in whatever
    /// saves, leaves or hands over the world.
    pub(crate) fn finish_background_save(&mut self) {
        match self.join_background_save() {
            Some(Ok(bytes)) => self.saved_size(bytes, true),
            Some(Err(why)) => self.autosave_failed(&why),
            None => {}
        }
    }

    /// [`Self::finish_background_save`], leaving the caller to say how it went.
    pub(crate) fn join_background_save(&mut self) -> Option<Result<u64, String>> {
        let done = self.background_save.take()?.finish();
        if let Some(host) = &self.hosted_server {
            done.tell(&host.server);
        }
        #[cfg(test)]
        save_transaction::rehearsal_timing::add(done.stages);
        Some(done.saved)
    }
}

impl GameServer {
    /// The dedicated server's save while it runs: [`GameServer::save`], written on
    /// a thread of its own. A world's first save, and one too large to copy, are
    /// still written here. `false`: the last one is still being written, so ask again.
    pub(crate) fn save_in_background(&self) -> bool {
        self.poll_background_save();
        if self.background_save.borrow().is_some() {
            return false;
        }
        match self.start_background_save() {
            Ok(true) => {}
            Ok(false) => {
                self.save();
            }
            Err(why) => self.report_save(&Err(why)),
        }
        true
    }

    /// Take this moment and start writing it. `Ok(false)`: it has to be saved here.
    pub(crate) fn start_background_save(&self) -> Result<bool, String> {
        if save::is_first_save(&save::world_dir(&self.world_name)) {
            return Ok(false);
        }
        #[cfg(test)]
        let copying = save_transaction::rehearsal_timing::span("copy sections");
        let Some(mut copy) = self.world.save_copy(save::ChunksToWrite::EveryHeldChunk, most_sections()) else {
            return Ok(false);
        };
        copy.exhibits.clone_from(&self.world.exhibits);
        #[cfg(test)]
        drop(copying);
        #[cfg(test)]
        let _record = save_transaction::rehearsal_timing::span("make the record ready");
        let ready = self.ready_save(self.selected_local_personal.as_ref())?;
        if ready.first_save {
            return Ok(false);
        }
        let running = Running::start(Job {
            root: ready.dir,
            target: Target::Dedicated,
            encoded: ready.encoded,
            meta: None,
            world: copy,
            rows: Some(ready.joiner_rows),
        })?;
        *self.background_save.borrow_mut() = Some(running);
        Ok(true)
    }

    /// Every turn of the server's loop: settle a save that is over.
    pub(crate) fn poll_background_save(&self) {
        let over = self.background_save.borrow().as_ref().is_some_and(Running::is_over);
        if over {
            self.finish_background_save();
        }
    }

    /// Wait for a save under way and settle it. First thing in every other save.
    pub(crate) fn finish_background_save(&self) {
        if let Some(saved) = self.join_background_save() {
            self.report_save(&saved);
        }
    }

    /// [`Self::finish_background_save`], leaving the caller to say how it went.
    pub(crate) fn join_background_save(&self) -> Option<Result<(), String>> {
        let done = self.background_save.borrow_mut().take()?.finish();
        done.tell(self);
        self.note_stored();
        if let Ok(bytes) = done.saved {
            self.note_headroom(bytes);
        }
        Some(done.saved.map(|_| ()))
    }
}

#[cfg(test)]
#[path = "background_save_tests.rs"]
pub(crate) mod tests;
