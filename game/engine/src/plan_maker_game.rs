//! Tier 3 S11 step H2 — the client's half of the maker lines, "Show this is mine" and "Name your copy": what a
//! local seat's plaque window and Plan inspect window show (`plan_claim::maker_lines`, its names from the roster
//! now, `plan_claim::present_name`), whether the seat is offered the claim, and the presses. The rules are
//! `plan_claim`'s. A joined seat sees no lines and is offered nothing here (S6b).

use crate::authorship::AuthorKey;
use crate::plan::PlanData;
use crate::plan_claim;
use crate::plan_mark::MarkKey;
use crate::plan_tables::DesignHash;
use crate::plan_ui::InspectMaker;

/// What a window shows of who made its Plan, and the claim it offers (the mark and the design hash its proof
/// signs), if any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MakerView {
    pub lines: Vec<String>,
    pub claim: Option<(MarkKey, DesignHash)>,
}

impl crate::GameState {
    /// The npub of the persona signed in at seat 0 now, as the tables write it (`None` signed out, on the web).
    fn seat_0_npub(&self) -> Option<String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let crate::persona_store::Owner::Persona(pk) = crate::plan_tables::seat_owner(0) {
            return crate::hosted_server::verified_npub(Some(pk));
        }
        None
    }

    /// The key the tables would record for seat `pidx`'s persona, when it is signed in (only seat 0 ever is,
    /// `plan_tables::seat_owner`); `None` signed out and on the web.
    fn viewer_key(&self, pidx: usize) -> Option<AuthorKey> {
        #[cfg(not(target_arch = "wasm32"))]
        if let crate::persona_store::Owner::Persona(pk) = crate::plan_tables::seat_owner(pidx) {
            return plan_claim::claimant_key(&pk);
        }
        let _ = pidx;
        None
    }

    /// The roster name `key` has now ([`plan_claim::present_name`]): a joiner's while it is in the world, or
    /// seat 0's when `key` is the persona signed in there.
    pub(crate) fn maker_present_name(&self, key: &AuthorKey) -> Option<String> {
        let hosted = self.hosted_server.as_ref();
        let joiner = |k: &AuthorKey| hosted.and_then(|hs| hs.roster_name(k));
        let own = self.seat_0_npub();
        let seat_0 = own.as_deref().map(|n| (n, hosted.and_then(|hs| hs.roster_name(&AuthorKey::Local(0)))));
        plan_claim::present_name(key, &joiner, seat_0)
    }

    /// What seat `pidx`'s window shows for a body of `design` carrying `mark`, and whether it offers the
    /// claim: a seat signed in as a persona that keeps this mark's secret and does not hold it here yet, in a
    /// world that keeps the tables. Nothing at all on a joined client (its world keeps no tables).
    fn maker_view(&mut self, pidx: usize, design: Option<DesignHash>, mark: Option<MarkKey>) -> MakerView {
        if self.joined() {
            return MakerView::default();
        }
        // S11b, S11-02 — a mark with no row here that signed this design is not shown (nor claimed).
        let mark = plan_claim::shown_mark(&self.world.plan_tables, design.as_ref(), mark);
        let viewer = self.viewer_key(pidx);
        let lines = plan_claim::maker_lines_for(
            &self.world.plan_tables,
            design.as_ref(),
            mark,
            &|k| self.maker_present_name(k),
            viewer.as_ref(),
        );
        let claim = match (design, mark) {
            (Some(design), Some(mark)) => self.offers_claim(pidx, design, mark).then_some((mark, design)),
            _ => None,
        };
        MakerView { lines, claim }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn offers_claim(&mut self, pidx: usize, design: DesignHash, mark: MarkKey) -> bool {
        use crate::persona_store::Owner;
        if self.world.plan_keep.role() != crate::plan_keep::KeepRole::Keeps {
            return false;
        }
        let owner = crate::plan_tables::seat_owner(pidx);
        let Owner::Persona(pk) = owner else { return false };
        if plan_claim::claimant_key(&pk).is_some_and(|me| plan_claim::holds(&self.world.plan_tables, &design, &mark, &me)) {
            return false;
        }
        let cache: &mut plan_claim::SeatCache = &mut self.players[pidx].maker_cache;
        match cache.secret {
            Some((p, m, kept)) if p == pk && m == mark => kept,
            _ => {
                let kept = plan_claim::secret_kept(&crate::data_dir::data_root(), owner, &mark);
                cache.secret = Some((pk, mark, kept));
                kept
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn offers_claim(&mut self, _pidx: usize, _design: DesignHash, _mark: MarkKey) -> bool {
        false
    }

    /// The maker view of the Plan item `plan` in seat `pidx`'s inspect window.
    pub(crate) fn item_maker(&mut self, pidx: usize, plan: &PlanData) -> MakerView {
        let design = (!self.joined()).then(|| crate::plan_wash::design_hash(plan));
        self.maker_view(pidx, design, plan.mark)
    }

    /// The maker view of the plaque at `cell` in seat `pidx`'s window: the mark its row carries, and the design
    /// hash that mark's row signed, or (an unmarked plaque) the kept body's.
    pub(crate) fn plaque_maker(&mut self, pidx: usize, cell: (i32, i32, i32)) -> MakerView {
        if self.joined() {
            return MakerView::default();
        }
        let mark = self.world.architect_plaques.get(&cell).and_then(|p| p.mark);
        let design = match mark.and_then(|m| self.world.plan_tables.marks.get(&m)) {
            Some(row) => Some(row.design_hash),
            None => self.kept_design(pidx, cell),
        };
        #[allow(unused_mut)] // the web adds no lines
        let mut view = self.maker_view(pidx, design, mark);
        // S11b, S11-16 (ruling R2) — "After a design by <two words>" for each verified ancestor mark the row
        // carries, under the plaque's own mark line.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let after = self.after_design(pidx, mark);
            let at = usize::from(mark.is_some()).min(view.lines.len());
            view.lines.splice(at..at, after);
        }
        view
    }

    /// The "After a design by" lines for the row of `mark` (`plan_claim::after_design_lines`), worked out once
    /// per row as it stands for seat `pidx`.
    #[cfg(not(target_arch = "wasm32"))]
    fn after_design(&mut self, pidx: usize, mark: Option<MarkKey>) -> Vec<String> {
        let Some(key) = mark else { return Vec::new() };
        let Some(row) = self.world.plan_tables.marks.get(&key) else { return Vec::new() };
        let cache = &mut self.players[pidx].maker_cache.after_design;
        if let Some((k, r, lines)) = cache.as_ref()
            && *k == key
            && r == row
        {
            return lines.clone();
        }
        let lines = plan_claim::after_design_lines(&self.world.plan_tables, Some(&row.design_hash), mark);
        *cache = Some((key, row.clone(), lines.clone()));
        lines
    }

    /// The design hash of the body the keep binds at `cell`, looked up once per body for seat `pidx`.
    fn kept_design(&mut self, pidx: usize, cell: (i32, i32, i32)) -> Option<DesignHash> {
        if self.world.plan_keep.role() != crate::plan_keep::KeepRole::Keeps {
            return None;
        }
        let marker = self.world.plan_keep.binding(cell)?.marker;
        if let Some((m, design)) = self.players[pidx].maker_cache.kept_design
            && m == marker
        {
            return Some(design);
        }
        let body = crate::plan_copy::body_for(&mut self.world, cell).ok()?;
        let design = crate::plan_wash::design_hash(&body);
        self.players[pidx].maker_cache.kept_design = Some((marker, design));
        Some(design)
    }

    /// Seat `pidx` pressed "Show this is mine" for `mark` of `design` (decision 7): the authority's challenge,
    /// the seat's signature, the authority's check, then a line saying how it went.
    pub(crate) fn press_show_this_is_mine(&mut self, pidx: usize, mark: MarkKey, design: DesignHash) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.joined() {
                return;
            }
            let owner = crate::plan_tables::seat_owner(pidx);
            let words = match plan_claim::claim_as_local_seat(&mut self.world, &crate::data_dir::data_root(), owner, mark, design) {
                Ok(()) => plan_claim::SHOWN_AS_YOURS,
                Err(refusal) => refusal.words(),
            };
            self.toast = Some((words.to_string(), web_time::Instant::now() + web_time::Duration::from_secs(3)));
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (pidx, mark, design);
    }

    /// The inspect window's S11 rows for seat `pidx` and `plan`: the maker lines, the claim, and "Name your copy"
    /// (the keyboard's seat, in a world it owns).
    pub(crate) fn inspect_maker(&mut self, pidx: usize, plan: &PlanData) -> (InspectMaker, Option<(MarkKey, DesignHash)>) {
        let view = self.item_maker(pidx, plan);
        let naming = pidx == 0 && !self.joined() && plan.marker.is_none();
        // Tier 3 S11 H3b-2 — "Save to file" for seat 0 (the pointer's seat) where this build has file actions.
        let save_to_file = pidx == 0 && !self.joined() && plan.marker.is_none() && cfg!(not(any(target_arch = "wasm32", target_os = "android")));
        // Tier 3 S14 — "Save to file with my name" for the maker: a marked Plan whose mark's secret the seat's
        // persona keeps (`NameTravels` is asked at the press).
        let save_with_name = save_to_file && plan.mark.is_some_and(|m| self.keeps_mark_secret(pidx, m));
        (InspectMaker { lines: view.lines, claim: view.claim.is_some(), naming, save_to_file, save_with_name }, view.claim)
    }

    /// Tier 3 S14 — whether seat `pidx` is signed in as a persona that keeps `mark`'s secret (the maker), read
    /// once per persona and mark (the claim's cache).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn keeps_mark_secret(&mut self, pidx: usize, mark: MarkKey) -> bool {
        use crate::persona_store::Owner;
        let owner = crate::plan_tables::seat_owner(pidx);
        let Owner::Persona(pk) = owner else { return false };
        let cache: &mut plan_claim::SeatCache = &mut self.players[pidx].maker_cache;
        match cache.secret {
            Some((p, m, kept)) if p == pk && m == mark => kept,
            _ => {
                let kept = plan_claim::secret_kept(&crate::data_dir::data_root(), owner, &mark);
                cache.secret = Some((pk, mark, kept));
                kept
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn keeps_mark_secret(&mut self, _pidx: usize, _mark: MarkKey) -> bool {
        false
    }

    /// Seat `pidx` names the Plan in its bag slot `slot` (decision 10): only its name changes, the body is
    /// remembered under its new marker as a capture's is, and nothing happens on a joined client.
    pub(crate) fn name_held_copy(&mut self, pidx: usize, slot: usize, name: &str) -> bool {
        if self.joined() || pidx != 0 {
            return false;
        }
        // Tier 3 books — a Plan's name is player writing others can read: the writing gate.
        if let Some(line) = self.writing_refusal() {
            self.refuse_joined(line);
            return false;
        }
        let inventory = &mut self.players[pidx].inventory;
        let Some(mut stack) = inventory.slot(slot).cloned() else { return false };
        let crate::item::Item::Plan(plan) = &mut stack.item else { return false };
        if !plan_claim::name_copy(plan, name) {
            return false;
        }
        crate::plan_store::remember(plan);
        inventory.set_slot(slot, Some(stack));
        true
    }
}
