//! The browser's save barrier. At the next frame boundary take one snapshot
//! of the entire finished tick. Hold the live world until its transaction
//! commits or fails. A continuation belongs to one attempt in one visit.
//! The callback owns only its own result slot, never the menu or meta cache.

use std::{cell::Cell, rc::Rc};

use crate::{save::WorldMeta, world_exit::ExitTo};

#[cfg(target_arch = "wasm32")]
pub(crate) type AfterLeave = Box<dyn FnOnce(&mut crate::GameState)>;

pub(crate) enum Request<T> {
    Background,
    InPlace,
    Leave(ExitTo, T),
}

pub(crate) struct CommittedWorld {
    name: String,
    meta: Box<WorldMeta>,
    revision: String,
    /// Uncompressed archive length for this particular committed write.
    length: u64,
}

impl CommittedWorld {
    fn recovered(&self, requested: &str) -> bool {
        self.name != requested
    }
}

type Reply = Rc<Cell<Option<Result<CommittedWorld, String>>>>;

#[derive(Default)]
pub(crate) enum WebSave<T> {
    #[default]
    Idle,
    Requested(String, Request<T>),
    Writing(String, Request<T>, Reply, web_time::Instant),
}

enum Step<T> {
    Idle,
    Start(Reply),
    Waiting,
    Slow,
    Failed(String),
    Committed(CommittedWorld, Request<T>),
}

impl<T> WebSave<T> {
    pub(crate) fn busy(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    fn request(&mut self, world: &str, action: Request<T>) {
        // A periodic save and a player's leave can fall in the same frame.
        // Both want the same finished tick. Preserve the most specific request.
        match self {
            Self::Idle | Self::Requested(_, Request::Background) => {}
            Self::Requested(_, Request::InPlace) if matches!(action, Request::Leave(..)) => {}
            _ => return,
        }
        *self = Self::Requested(world.to_owned(), action);
    }

    fn step(&mut self, current: &str) -> Step<T> {
        match std::mem::take(self) {
            Self::Requested(name, action) if name == current => {
                let reply = Reply::default();
                *self = Self::Writing(name, action, reply.clone(), web_time::Instant::now());
                Step::Start(reply)
            }
            Self::Writing(name, action, reply, began) if name == current => match reply.take() {
                Some(Ok(saved)) => Step::Committed(saved, action),
                Some(Err(why)) => Step::Failed(why),
                None => {
                    *self = Self::Writing(name, action, reply, began);
                    if began.elapsed().as_millis() >= 200 { Step::Slow } else { Step::Waiting }
                }
            },
            // Reset also drops the reply slot across two visits to the same name.
            _ => Step::Idle,
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl crate::GameState {
    pub(crate) fn request_web_save(&mut self, action: Request<AfterLeave>) {
        self.web_save.request(&self.world_name, action);
    }

    /// Capture and validation are synchronous. Only IndexedDB owns the commit.
    fn start_web_write(&self, reply: Reply) -> Result<(), String> {
        let quests = crate::quest_npcs::capture(self.world.quest_scope, &self.ecs)?;
        let snapshot = crate::save::try_build_world_save(
            &self.world, &self.players, self.biome_gen.seed,
            &crate::save::carts_to_saved(&self.ecs),
            &crate::save::tamed_mobs_to_saved(&self.ecs)?,
            quests.as_ref(), Some(&self.clock_to_save()),
        )?;
        let name = self.world_name.clone();
        let mut meta = Box::new(crate::save::load_world_meta(&name));
        meta.version = meta.version.saturating_add(1);
        meta.claim_owner(crate::save::current_owner_pubkey().as_deref());
        meta.total_work = self.world.total_work;
        meta.total_ticks = self.world.total_ticks;
        let (blob, length) = crate::world_archive::pack_world_and_size(
            &meta, &snapshot, &self.world, &self.pending_exhibit_images,
        )?;
        let json = serde_json::to_string(&meta).map_err(|e| format!("meta serialise: {e}"))?;
        let namespace = crate::save::wasm_storage_key();
        let base = self.web_revision.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let written = crate::wasm_save::save_world_wasm(&namespace, &name, blob, json, base).await;
            reply.set(Some(written.map(|receipt| {
                receipt.card.apply(&mut meta);
                CommittedWorld { name: receipt.name, meta, revision: receipt.revision, length }
            })));
        });
        Ok(())
    }

    /// Called even in pause and on Trial end cards, before any input or tick.
    /// Returning true leaves the old frame on screen for short transactions.
    pub(crate) fn poll_web_save(&mut self) -> bool {
        if !self.web_save.busy() {
            return false;
        }
        self.reset_tick_timing();
        match self.web_save.step(&self.world_name) {
            Step::Idle => return false,
            Step::Start(reply) => {
                if let Err(why) = self.start_web_write(reply.clone()) {
                    reply.set(Some(Err(why)));
                }
            }
            Step::Waiting => {}
            Step::Slow => self.draw_web_saving(),
            Step::Failed(why) => {
                self.session_saves.note_save(false);
                self.show_save_failed(&why);
                return false;
            }
            Step::Committed(saved, action) => {
                // A different tab saved first. Follow our own copy for every
                // subsequent save, including a queued Save and Quit.
                let recovered = saved.recovered(&self.world_name);
                self.world_name = saved.name;
                self.web_revision = wasm_bindgen::JsValue::from_str(&saved.revision);
                crate::save::WASM_META_CACHE.with(|cache| {
                    cache.borrow_mut().insert(self.world_name.clone(), *saved.meta);
                });
                // A periodic web save replaces the main record too.
                self.saved_size(saved.length, matches!(action, Request::Background));
                match action {
                    Request::Leave(to, after) => {
                        // The save has landed. Run only the common teardown.
                        if self.leave_world(crate::world_exit::SaveChoice::Abandon, to) {
                            after(self);
                        }
                    }
                    Request::InPlace if self.session_saves.size_notice.is_none() => {
                        self.toast = Some((
                            "World saved in this browser.".into(),
                            web_time::Instant::now() + std::time::Duration::from_secs(3),
                        ));
                    }
                    Request::Background | Request::InPlace => {}
                }
                if recovered {
                    let message = "Another tab changed this world. Your visit is saved as a separate recovered copy.";
                    if let crate::GameMode::Menu(menu) = &mut self.mode {
                        menu.notice = Some(match menu.notice.take() {
                            Some(also) => format!("{message} {also}"),
                            None => message.to_owned(),
                        });
                    } else {
                        self.toast = Some((message.into(), web_time::Instant::now() + std::time::Duration::from_secs(7)));
                    }
                }
                return false;
            }
        }
        self.input.end_frame();
        self.window.request_redraw();
        true
    }

    fn draw_web_saving(&mut self) {
        let input = self.renderer.egui.begin_frame(self.window.winit());
        let ctx = &self.renderer.egui.ctx;
        ctx.begin_pass(input);
        egui::Area::new(egui::Id::new("saving_world"))
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .interactable(false)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.spinner();
                    ui.heading("Saving your world…");
                    ui.label("Keep this tab open.");
                });
            });
        if let Some(win) = self.window.winit_arc() {
            if let Err(e) = self.renderer.render_menu_only(win) {
                log::warn!("Saving screen: {e:?}");
            }
        } else {
            self.renderer.egui.end_frame_discard();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn committed(name: &str) -> CommittedWorld {
        CommittedWorld {
            name: name.into(),
            meta: Box::new(WorldMeta::new(name)),
            revision: "ours".into(),
            length: 1234,
        }
    }

    #[test]
    fn a_conflict_follows_the_new_name_only_after_the_copy_commits() {
        let mut save = WebSave::<()>::default();
        save.request("bankside", Request::InPlace);
        let Step::Start(reply) = save.step("bankside") else { panic!() };
        reply.set(Some(Ok(committed("bankside (recovered)"))));
        let Step::Committed(copy, Request::InPlace) = save.step("bankside") else { panic!() };
        assert!(copy.recovered("bankside"));
        assert_eq!(copy.name, "bankside (recovered)");
        assert_eq!(copy.revision, "ours");
        assert!(!copy.recovered(&copy.name));
    }

    #[test]
    fn a_leave_waits_for_the_finished_tick_and_only_fires_after_commit() {
        let mut save = WebSave::default();
        save.request("valley", Request::Background);
        save.request("valley", Request::InPlace);
        save.request("valley", Request::Leave(ExitTo::Lobby, "trial"));
        save.request("valley", Request::Background);
        assert!(save.busy());
        let Step::Start(reply) = save.step("valley") else { panic!("start one snapshot") };
        save.request("valley", Request::Leave(ExitTo::Quit, "duplicate"));
        assert!(matches!(save.step("valley"), Step::Waiting | Step::Slow));
        reply.set(Some(Ok(committed("valley"))));
        let Step::Committed(saved, Request::Leave(ExitTo::Lobby, "trial")) = save.step("valley") else {
            panic!("resume exactly the requested hop")
        };
        assert_eq!(saved.meta.display_name, "valley");
        assert_eq!(saved.length, 1234);
        assert!(matches!(save.step("valley"), Step::Idle));
    }

    #[test]
    fn a_failed_write_publishes_no_metadata_or_leave_and_frees_the_retry() {
        let mut save = WebSave::default();
        save.request("quarry", Request::Leave(ExitTo::Quit, ()));
        let Step::Start(reply) = save.step("quarry") else { panic!() };
        reply.set(Some(Err("quota".to_owned())));
        assert!(matches!(save.step("quarry"), Step::Failed(why) if why == "quota"));
        assert!(!save.busy());
        save.request("quarry", Request::InPlace);
        let Step::Start(retry) = save.step("quarry") else { panic!() };
        reply.set(Some(Ok(committed("late"))));
        assert!(matches!(save.step("quarry"), Step::Waiting | Step::Slow));
        retry.set(Some(Ok(committed("retried"))));
        assert!(matches!(save.step("quarry"), Step::Committed(saved, Request::InPlace) if saved.length == 1234 && saved.meta.display_name == "retried"));
    }

    #[test]
    fn a_late_commit_cannot_leave_another_world_or_a_later_visit() {
        let mut save = WebSave::default();
        save.request("lake", Request::Leave(ExitTo::Quit, ()));
        let Step::Start(first) = save.step("lake") else { panic!() };
        first.set(Some(Ok(committed("lake"))));
        assert!(matches!(save.step("quarry"), Step::Idle));
        save.request("quarry", Request::Leave(ExitTo::Quit, ()));
        let Step::Start(previous) = save.step("quarry") else { panic!() };
        save = WebSave::default();
        previous.set(Some(Ok(committed("quarry"))));
        assert!(matches!(save.step("quarry"), Step::Idle));
    }
}
