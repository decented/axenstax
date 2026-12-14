//! The joined Foundation Stone window (Spec W §3.3, §3.5, §7): what a signed-in joiner is shown at a stone, and the two
//! things it may ask there, served by the same `works::` functions a local seat calls, as the persona the server
//! verified for its connection and nothing else.
//!
//! - **Choosing a Work** (`WorkItemOp::Pick`) is for the place's people. Each Work is listed with why it may not be
//!   begun here; `works::pick::pick` judges again when one is chosen.
//! - **Starting a stage** (`WorkItemOp::BuildStage`) is for the place's people too, in Mirror. The body's offer is the
//!   stage and its price; the blocks leave the server's copy and, by the numbered `LockMaterials`, the client's, as for
//!   a Plan built from a joined seat (`plan_build`). Everyone else may lay the stage by hand.
//!
//! Nothing here needs a local seat or the world's owner: on a dedicated server a place's people begin and raise a Work
//! with its founder away.

use super::*;
use crate::item_actions::ItemNote;
use crate::works::build::{self, StageStart, StartRefusal};
use crate::works::pick::{self, Actor, Request};
use crate::works::sockets::SIGN_IN;
use crate::works::state::WorkKey;
use crate::works_wire::{text, Line, OfferKeys, SiteVerdicts, StageOffer, StageQuote, WorkBody, WorkChoice, WorkTarget, MAX_QUOTE};

/// The stone window's line above the Works to choose from.
pub(crate) const CHOOSE: &str = "Choose a Great Work for this place.";
/// Beside a stage its viewer cannot start from here.
pub(crate) const LAY_BY_HAND: &str = "Lay this stage by hand, block by block.";
/// Beside a joiner's "Build the <stage>": only a local seat's window can stop one.
pub(crate) const NO_STOP: &str = "Once it starts, it can't be stopped from here.";

fn list<T, const N: usize>(mut v: Vec<T>) -> crate::action_wire::BoundedList<T, N> {
    v.truncate(N);
    crate::action_wire::BoundedList::new(v).expect("truncated to the bound")
}

/// The stone window's lines for the Work in row `at`, as `raw` sees them (none: a keyless joiner).
fn work_lines(world: &crate::world::World, at: usize, raw: Option<&WorkKey>) -> (String, Vec<String>) {
    let Some(w) = world.works.get(at) else { return (crate::works_ui::TITLE.to_string(), Vec::new()) };
    let Some(def) = crate::works::def::work(w.id) else { return (crate::works_ui::TITLE.to_string(), Vec::new()) };
    let mut lines = vec![format!("Chosen on day {}.", w.started_day)];
    if w.under_way() && let Some(line) = crate::works_ui::site_hint(w.id, w.stage) {
        lines.push(line.to_owned());
    }
    for (i, l) in crate::works_ui::stage_lines(def).into_iter().enumerate() {
        let now = w.under_way() && usize::from(w.stage) == i;
        lines.push(if now { format!("{l} (under way)") } else { l });
    }
    if !w.under_way() {
        lines.push("Raised.".to_string());
    }
    let (keystones, garden) = (crate::works::sockets::view_joined(world, at, raw), crate::works::garden::view(world, at));
    if w.under_way() && world.places.creative {
        lines.push(crate::works_ui::CREATIVE_WAITS.to_string());
    }
    if w.under_way() && keystones.is_none() && garden.is_none() && let Some(line) = crate::works_ui::paper_line(w.id, w.stage) {
        lines.push(line.to_string());
    }
    if let Some(k) = keystones {
        lines.extend(crate::works_ui::keystone_lines(&k));
    }
    if let Some(g) = garden {
        lines.push(crate::works_ui::garden_line(&g));
    }
    (def.name.clone(), lines)
}

impl HostedServer {
    /// Are the Great Works asleep here (a `--no-lend` host, whose own world raises none)?
    pub(super) fn works_asleep(&self) -> bool {
        self.mirrors_host_plots() || pick::asleep()
    }

    /// Joiner `i` as an actor at a Great Work (`None`: keyless, who begins nothing).
    fn work_actor(&self, i: usize) -> Option<Actor> {
        Actor::joiner(self.server.players.get(i)?.verified_pubkey)
    }

    /// Read the sites of every Work for joiner `i` at the stone `target`, where none is chosen: at an `opening`, or once the
    /// 20 ticks since its last reading (of any stone) are up and this stone has not been read. A keyless joiner's are never
    /// read: it can choose none.
    pub(super) fn read_work_sites(&mut self, i: usize, target: WorkTarget, opening: bool) {
        let WorkTarget::Stone(stone) = target else { return };
        let tick = self.server_tick;
        let cell = (stone[0], stone[1], stone[2]);
        if self.works_asleep() || self.server.world.works.at_stone(cell).is_some() || !self.work_view_stands(i, target) {
            return;
        }
        let Some(slot) = self.work_slots.get(i) else { return };
        // A view already showing this stone's reading keeps it: the player opens the window again to look again.
        if !slot.sites_due(tick) || (!opening && slot.sites_at(stone).is_some()) {
            return;
        }
        let Some(actor) = self.work_actor(i) else { return };
        let (world, registry) = (&self.server.world, &self.server.registry);
        let rows = crate::works::def::bundled()
            .iter()
            .map(|def| (def.id, crate::works::site::check(world, registry, def, cell, &actor.standing).err().map(|why| why.line_for(def.id))))
            .collect();
        self.work_slots[i].keep_sites(SiteVerdicts { stone, tick, rows });
    }

    /// The Foundation Stone's body for joiner `i`, the offer behind it and the Work's Place incarnation (0: none chosen).
    pub(super) fn stone_body(&self, i: usize, stone: [i32; 3]) -> (WorkBody, OfferKeys, u32) {
        let world = &self.server.world;
        let line = |l: &str| -> Line { text(l) };
        let body = |name: &str, lines: Vec<String>, choices: Vec<WorkChoice>, build: Option<StageOffer>, note: Option<&'static str>| WorkBody::Stone {
            name: text(name),
            lines: list(lines.iter().map(|l| line(l)).collect()),
            choices: list(choices),
            build,
            note: note.map(line),
        };
        if self.works_asleep() {
            return (body(crate::works_ui::TITLE, vec![pick::ASLEEP_LINE.to_string()], Vec::new(), None, None), OfferKeys::default(), 0);
        }
        let note = self.work_slots.get(i).and_then(|s| s.open()).filter(|o| o.target == Some(WorkTarget::Stone(stone))).and_then(|o| o.note);
        let raw = crate::works::keys::joiner(self.server.players.get(i).and_then(|sp| sp.verified_pubkey));
        let Some(at) = world.works.at_stone((stone[0], stone[1], stone[2])) else {
            let choices: Vec<WorkChoice> = if raw.is_none() {
                crate::works::def::bundled()
                    .iter()
                    // Signing in would not help with a Work this world can never begin.
                    .map(|d| WorkChoice { id: d.id, refusal: Some(line(crate::works::site::check_always_on(world, d).map_or_else(|why| why.line(), |()| SIGN_IN))) })
                    .collect()
            } else {
                let sites = self.work_slots.get(i).and_then(|s| s.sites_at(stone));
                sites.map(|s| s.rows.iter().map(|&(id, why)| WorkChoice { id, refusal: why.map(line) }).collect()).unwrap_or_default()
            };
            return (body(crate::works_ui::TITLE, vec![CHOOSE.to_string()], choices, None, note), OfferKeys::default(), 0);
        };
        let (name, mut lines) = work_lines(world, at, raw.as_ref());
        // S9-9 piece 2a — in a Raise step, the count of hands (about the Work, never a person) and how to hold.
        if let Some(r) = crate::works::raise::view(world, at, self.server.tick_counter, &self.server.works_bodies()) {
            lines.extend(crate::works_ui::raise_lines(&r));
        }
        let mut keys = OfferKeys::default();
        let offer = match self.stage_offer(i, at) {
            None => None,
            Some(Ok((quote, offer))) => {
                lines.push(NO_STOP.to_string());
                keys.quote = Some(quote);
                Some(offer)
            }
            Some(Err(why)) => {
                lines.extend(why.into_iter().map(str::to_string));
                None
            }
        };
        let incarnation = world.works.get(at).map_or(0, |w| w.incarnation);
        (body(&name, lines, Vec::new(), offer, note).trimmed(), keys, incarnation)
    }

    /// The stage build joiner `i` may start at the Work in row `at`, or the lines that say why it may not. `None`: no Build
    /// step is under way.
    fn stage_offer(&self, i: usize, at: usize) -> Option<Result<(StageQuote, StageOffer), Vec<&'static str>>> {
        let world = &self.server.world;
        let w = world.works.get(at)?;
        let def = crate::works::def::work(w.id)?;
        build::current_build(def, w)?;
        if let Some(anchor) = w.stage_anchor {
            let crew = world.construction_anchors.get(&anchor).is_some_and(|d| crate::places::crews::boosted(world, anchor, d));
            return Some(Err(vec![crate::works_ui::under_way_line(crew)]));
        }
        let Some(actor) = self.work_actor(i) else { return Some(Err(vec![SIGN_IN])) };
        let member = world
            .places
            .places
            .get(&w.place)
            .filter(|p| !p.removed() && p.incarnation == w.incarnation)
            .is_some_and(|p| crate::places::standing::is_member(p, Some(&actor.standing)));
        if !member {
            return Some(Err(vec![StartRefusal::NotAMember.line(), LAY_BY_HAND]));
        }
        // BRIDGE: a Strict window has no materials lock for a build (a joined Plan build is refused there too) — replace
        // when Strict stages `WindowEvent::LockMaterials`.
        if !self.mirror_slot(i) {
            return Some(Err(vec![LAY_BY_HAND]));
        }
        let rows = if self.server.play_mode.is_creative() { Vec::new() } else { build::stage_quote(world, w.stone)? };
        if rows.len() > MAX_QUOTE {
            log::error!("works: the {} stage's quote has {} kinds, past the {MAX_QUOTE} an offer carries", def.name, rows.len());
            return Some(Err(vec![LAY_BY_HAND]));
        }
        let offer = StageOffer { label: text(&crate::works_ui::build_label(def, w.stage)), rows: list(rows.clone()) };
        Some(Ok((StageQuote { stage: w.stage, rows }, offer)))
    }

    /// A joiner's op at the stone its open view is on: the view under `opening` still stands on `stone`.
    fn stone_view_stands(&self, i: usize, stone: [i32; 3], opening: u32) -> bool {
        let target = WorkTarget::Stone(stone);
        self.work_slots.get(i).is_some_and(|s| s.names_open(target, opening)) && self.work_view_stands(i, target)
    }

    /// Joiner `i` chooses Work `id` at `stone`, from its open view. A refusal is written in the window, which is sent
    /// again at once either way.
    pub(super) fn pick_for_joiner(&mut self, i: usize, stone: [i32; 3], opening: u32, id: u8) -> Result<(), ItemNote> {
        if self.works_asleep() {
            return Err(ItemNote::NotYet);
        }
        let Some(actor) = self.work_actor(i) else { return Err(ItemNote::SignInToHelp) };
        if !self.stone_view_stands(i, stone, opening) {
            return Err(ItemNote::LookAgain);
        }
        if !self.server.play_mode.can_edit_world() {
            return Err(ItemNote::NotHere);
        }
        // Only a Work the window offered is judged, so a site is never read more often than it was shown.
        let offered = self.work_slots[i].sites_at(stone).is_some_and(|s| s.rows.iter().any(|&(w, why)| w == id && why.is_none()));
        if !offered || self.server.world.works.at_stone((stone[0], stone[1], stone[2])).is_some() {
            return Err(ItemNote::LookAgain);
        }
        let tick = self.server.tick_counter;
        let req = Request { id, stone: (stone[0], stone[1], stone[2]), owner: None, tick, day: crate::shelf::day_of_tick(tick) };
        match pick::pick(&mut self.server.world, &self.server.registry, &actor, &req) {
            Ok(_) => {
                self.tell_stone_view(i, None);
                Ok(())
            }
            Err(why) => {
                self.work_slots[i].refuse_site(stone, id, why.line_for(id));
                self.tell_stone_view(i, Some(why.line_for(id)));
                Err(ItemNote::LookAgain)
            }
        }
    }

    /// Joiner `i` starts the stage build its open view offered (the caller checked the offer stands). The blocks are
    /// taken in this call or nothing happens. `Ok` is the number of the window event that takes them from the client's
    /// bag (0: none taken).
    pub(super) fn build_stage_for_joiner(&mut self, i: usize, stone: [i32; 3], opening: u32) -> Result<u32, ItemNote> {
        if self.works_asleep() {
            return Err(ItemNote::NotYet);
        }
        let Some(actor) = self.work_actor(i) else { return Err(ItemNote::SignInToHelp) };
        if !self.mirror_slot(i) || !self.server.play_mode.can_edit_world() {
            return Err(ItemNote::NotHere);
        }
        if !self.stone_view_stands(i, stone, opening) {
            return Err(ItemNote::LookAgain);
        }
        let Some(quote) = self.work_slots[i].open().and_then(|o| o.quote.clone()) else { return Err(ItemNote::LookAgain) };
        self.work_slots[i].spend_offer();
        let row = self.server.world.works.at_stone((stone[0], stone[1], stone[2])).and_then(|at| self.server.world.works.get(at));
        // A Creative price is nothing: one read in the other mode is an old one.
        let creative = self.server.play_mode.is_creative();
        if row.is_none_or(|w| w.stage != quote.stage) || (creative && !quote.rows.is_empty()) {
            self.tell_stone_view(i, Some(pick::LOOK_AGAIN));
            return Err(ItemNote::LookAgain);
        }
        // A seat whose record could not be saved after the debit, or whose window is mid-change, starts nothing.
        #[cfg(not(target_arch = "wasm32"))]
        if self.upload_not_now(i) || self.server.joiner_slot(i).is_err() {
            self.tell_stone_view(i, None);
            return Err(ItemNote::NotNow);
        }
        if !quote.rows.is_empty() && crate::window_events::fold_probe(&self.server.players[i], &quote.rows).is_err() {
            self.tell_stone_view(i, Some(StartRefusal::Start(crate::plan::BuildStartError::MissingMaterials(0, 0, 0)).line()));
            return Err(ItemNote::NeedsMaterials);
        }
        let positions: Vec<(i32, i32, i32)> = self
            .server
            .players
            .iter()
            .filter(|sp| sp.is_present_and_alive())
            .map(|sp| (sp.player.pos.x.floor() as i32, sp.player.pos.y.floor() as i32, sp.player.pos.z.floor() as i32))
            .collect();
        let start = StageStart {
            stone: (stone[0], stone[1], stone[2]),
            mode: if creative { "creative" } else { "survival" },
            quoted: &quote.rows,
            positions: &positions,
            owner: None,
        };
        let server = &mut self.server;
        if let Err(why) = build::start_stage_build(&mut server.world, &server.registry, &actor, &mut server.players[i].inventory, &start) {
            self.tell_stone_view(i, Some(why.line()));
            return Err(match why {
                StartRefusal::Unrecorded => ItemNote::NoRoomForBuilder,
                StartRefusal::Start(crate::plan::BuildStartError::MissingMaterials(..)) => ItemNote::NeedsMaterials,
                _ => ItemNote::LookAgain,
            });
        }
        let event = if quote.rows.is_empty() {
            0
        } else {
            let now = self.server.tick_counter;
            let sp = &mut self.server.players[i];
            let n = crate::window_events::queue(sp, crate::window_events::WindowEvent::LockMaterials { rows: quote.rows }, now);
            // Until a record captured after this debit is published, a save that cannot capture this seat stops
            // before its commit (as a joined Plan build's).
            #[cfg(not(target_arch = "wasm32"))]
            sp.lock_unsaved.set(true);
            n
        };
        self.tell_stone_view(i, None);
        Ok(event)
    }

    /// Send joiner `i`'s open stone view again now, with `note` under its buttons.
    fn tell_stone_view(&mut self, i: usize, note: Option<&'static str>) {
        let Some((target @ WorkTarget::Stone(stone), opening)) = self.work_slots.get(i).and_then(|s| s.open()).and_then(|o| Some((o.target?, o.opening))) else {
            return;
        };
        self.work_slots[i].set_note(note);
        let (body, keys, incarnation) = self.stone_body(i, stone);
        self.work_slots[i].adopt(incarnation);
        let tick = self.server_tick;
        let offer = self.work_slots[i].record_sent(body.clone(), keys, tick);
        self.send_work_reply(i, &crate::works_wire::WorkReply { target, incarnation, opening, offer, body: Some(body) });
    }
}
