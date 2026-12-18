//! Tier 3 S6a (decisions 6 to 9) — where a plaque's Plan is looked up, and how a local seat takes a copy of it.
//!
//! The lookup ([`body_for`]) reads the binding in the world's keep and nothing else. There is no fallback: a
//! lineage row holds no cells and no marker, so it cannot identify a body.
//!
//! Taking a copy ([`take_local`]) is the one purchase action: the plaque window's button, the pointer and a
//! controller's A all reach it, and it makes every check itself. It costs one Blueprint Paper, from a stack that
//! holds at least one, in the engine's order for a main-hand payment ([`paper_at`]); nothing in a Creative world
//! and nothing where Wood is free at the plaque's own cell (`places::copy_is_free`). The body is stored in the
//! Plan store before anything is taken, so a failed write takes nothing.
use crate::block::{self, BlockRegistry};
use crate::item::{Item, ItemStack};
use crate::plan::PlanData;
use crate::plan_mark::MarkKey;
use crate::play_mode::PlayMode;
use crate::player_slot::PlayerSlot;
use crate::world::World;

/// Why a copy cannot be had (decision 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyRefusal {
    /// No kept body for this plaque, or the kept one failed its checks when used.
    NotKept,
    /// A two-world `--no-lend` host: the keep sleeps.
    Asleep,
    /// Dead, a Spectator, or a browser seat other than the first (decision 9, [`offered`]). Silent.
    NotNow,
    /// The seat's own targeting ray does not reach the plaque first.
    OutOfReach,
    /// The ray reaches the cell, and it is no longer a plaque.
    NotThatBlock,
    /// No free slot for the Plan (judged before payment, on the bag as it is).
    NoRoom,
    /// The plaque's Plan, or its price, changed since the press began: nothing is taken, the window redraws.
    LookAgain,
    /// A paid copy and no Blueprint Paper anywhere in the seat's window.
    NoPaper,
    /// The Plan store could not write the body: nothing is taken, and a retry can succeed.
    NotSaved,
    /// Tier 3 S11 H4 (decision 12) — the plaque's mark, or an ancestor's, is on the host's refused list
    /// (asked at the copy action, before payment). Native only: the web reads no marks.
    #[cfg(not(target_arch = "wasm32"))]
    RefusedMark,
}

impl CopyRefusal {
    /// What the player is told (`NotNow` is silent: the empty string).
    pub fn words(self) -> &'static str {
        match self {
            CopyRefusal::NotKept => "This Plan was not kept here.",
            CopyRefusal::Asleep => "Copies are not taken while hosting with --no-lend.",
            CopyRefusal::NotNow => "",
            CopyRefusal::OutOfReach => "That's too far away.",
            CopyRefusal::NotThatBlock => "There's nothing to use there.",
            CopyRefusal::NoRoom => crate::plan_mint::MAKE_ROOM_TOAST,
            CopyRefusal::LookAgain => "This changed while you were looking. Look again.",
            CopyRefusal::NoPaper => "You need Blueprint Paper",
            CopyRefusal::NotSaved => "The Plan could not be saved on this computer.",
            #[cfg(not(target_arch = "wasm32"))]
            CopyRefusal::RefusedMark => crate::refused_marks::REFUSED_HERE,
        }
    }
}

/// The price line under the button (decision 10): free, or one paper.
pub const COSTS_ONE_PAPER: &str = "Costs 1 Blueprint Paper";
/// The price line where a copy is free.
pub const FREE_HERE: &str = "Free here";
/// What a browser seat other than the first is shown in place of the button (decision 9).
pub const FIRST_PLAYER_ONLY: &str = "The first player takes copies in the browser.";

/// Decision 9 — whether seat `seat` is offered a copy at all: every local seat on native, only seat 0 in the
/// browser (whose opener restores only seat 0's inventory from a save, so a later seat's copy would not come back).
pub fn offered(seat: usize, is_web: bool) -> bool {
    !is_web || seat == 0
}

/// The seat taking a copy: its slot (life, eye, look, what it holds and its whole window: the bag, the off-hand,
/// the crafting grid and the cursor), its index, the world's play mode and whether this is the browser build.
pub struct Seat<'a> {
    pub slot: &'a mut PlayerSlot,
    pub index: usize,
    pub mode: PlayMode,
    pub web: bool,
}

impl<'a> Seat<'a> {
    /// A local seat of this build.
    pub fn local(slot: &'a mut PlayerSlot, index: usize, mode: PlayMode) -> Self {
        Self { slot, index, mode, web: cfg!(target_arch = "wasm32") }
    }

    /// Decision 7 and 9 — a seat that may take a copy at all: offered, alive and not a Spectator (a Spectator
    /// has no inventory access, Spec 05). Adventure takes one as Survival and Creative do.
    pub(crate) fn may_take(&self) -> bool {
        offered(self.index, self.web) && !self.slot.is_dead() && !self.mode.is_spectator()
    }
}

/// What a seat was shown when its press began (decision 9): the bound body's marker, the plaque row's mark (the
/// maker lines' two words; S11b, S11-15) and whether the price line read "Free here". Taken at pointer-down
/// (egui reports a click on release) or on the frame of the A press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub marker: [u8; 32],
    pub mark: Option<MarkKey>,
    pub free: bool,
}

/// What the plaque window draws for a seat (decision 10): the bound body's marker, the plaque row's mark, the
/// price, and why the button is disabled (`NoRoom` or `NoPaper`), if it is. Reads only: it never stores a Plan
/// or takes anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quote {
    pub marker: [u8; 32],
    pub mark: Option<MarkKey>,
    pub free: bool,
    pub blocked: Option<CopyRefusal>,
}

impl Quote {
    /// What the press made under this quote was shown.
    pub fn shown(&self) -> Shown {
        Shown { marker: self.marker, mark: self.mark, free: self.free }
    }

    /// The line under the button.
    pub fn price_line(&self) -> &'static str {
        if self.free { FREE_HERE } else { COSTS_ONE_PAPER }
    }
}

/// The quote for `seat` at the plaque at `cell`: `NotNow` for a seat that may not take a copy (no button),
/// `Asleep` or `NotKept` where the keep has no binding to offer, or the plaque has no lineage row (decision
/// 10: the "not kept" line and Close; review of S6a, finding 4). The marker is the binding's, and its body
/// gets the same check the press makes ([`checked`]): a body that fails is dropped as the press drops it,
/// with every binding that shares it (review finding 5), and shows the "not kept" line, never a live
/// button. A body that passed is not inflated again while its stored entry is unchanged
/// (`PlanKeep::is_verified`).
pub fn quote(world: &mut World, seat: &Seat<'_>, cell: (i32, i32, i32)) -> Result<Quote, CopyRefusal> {
    if !seat.may_take() {
        return Err(CopyRefusal::NotNow);
    }
    let marker = bound_marker(world, cell)?;
    let Some(row) = world.architect_plaques.get(&cell) else {
        return Err(CopyRefusal::NotKept);
    };
    let mark = row.mark;
    if !world.plan_keep.is_verified(&marker) {
        if world.plan_keep.stored(&marker).and_then(|blob| checked(blob, marker)).is_none() {
            world.plan_keep.drop_body(&marker);
            return Err(CopyRefusal::NotKept);
        }
        world.plan_keep.set_verified(marker);
    }
    let free = crate::places::copy_is_free(world, cell.0, cell.2);
    let blocked = if seat.slot.inventory.free_slot_count() == 0 {
        Some(CopyRefusal::NoRoom)
    } else if !free && paper_at(seat.slot).is_none() {
        Some(CopyRefusal::NoPaper)
    } else {
        None
    };
    Ok(Quote { marker, mark, free, blocked })
}

/// The marker the keep binds at `cell`, by role (decision 6): asleep, off or unbound refuse.
fn bound_marker(world: &World, cell: (i32, i32, i32)) -> Result<[u8; 32], CopyRefusal> {
    match world.plan_keep.role() {
        crate::plan_keep::KeepRole::Keeps => {}
        crate::plan_keep::KeepRole::Asleep => return Err(CopyRefusal::Asleep),
        crate::plan_keep::KeepRole::Off => return Err(CopyRefusal::NotKept),
    }
    world.plan_keep.binding(cell).map(|b| b.marker).ok_or(CopyRefusal::NotKept)
}

/// Where one Blueprint Paper is taken from (decision 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaperAt {
    /// A bag slot (`0..36`).
    Bag(usize),
    OffHand,
    /// A crafting-grid cell, row-major (`0..9`).
    Grid(usize),
    Cursor,
}

fn is_paper(stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|s| s.count >= 1 && s.item == Item::Block(block::BLUEPRINT_PAPER))
}

/// Decision 8 — the first place in the seat's window holding a stack of at least one Blueprint Paper, in the
/// engine's own order for a main-hand payment (`joiner_actions::take_one_where` with the selected slot as its
/// hint): the selected slot, the rest of the bag in ascending slot order, the off-hand, the crafting grid in
/// row-major order, then the cursor. A stack restored with a count of zero is not paper. The quote and the
/// debit both ask here, so they agree.
pub fn paper_at(slot: &PlayerSlot) -> Option<PaperAt> {
    let inv = &slot.inventory;
    let selected = Some(slot.hotbar_slot).filter(|&h| h < 36 && is_paper(inv.slot(h)));
    if let Some(at) = selected.or_else(|| (0..36).find(|&i| is_paper(inv.slot(i)))) {
        return Some(PaperAt::Bag(at));
    }
    if is_paper(slot.offhand.as_ref()) {
        return Some(PaperAt::OffHand);
    }
    let grid = &slot.crafting_ui.grid;
    if let Some(k) = (0..9).find(|&k| is_paper(grid[k / 3][k % 3].as_ref())) {
        return Some(PaperAt::Grid(k));
    }
    is_paper(slot.crafting_ui.cursor_item.as_ref()).then_some(PaperAt::Cursor)
}

/// Take one unit from `cell`, emptying it at zero.
fn take_one(cell: &mut Option<ItemStack>) {
    if let Some(stack) = cell.as_mut() {
        stack.count = stack.count.saturating_sub(1);
        if stack.count == 0 {
            *cell = None;
        }
    }
}

/// Take the one paper at `at`. A grid debit recomputes the crafting result, as the window helper does
/// (`joiner_actions::take_owed_held`). Shared with the Drafting Table's action (`drafting`, decision 9).
pub(crate) fn debit(slot: &mut PlayerSlot, at: PaperAt) {
    match at {
        PaperAt::Bag(i) => {
            let mut cell = slot.inventory.take_slot(i);
            take_one(&mut cell);
            slot.inventory.set_slot(i, cell);
        }
        PaperAt::OffHand => take_one(&mut slot.offhand),
        PaperAt::Grid(k) => {
            take_one(&mut slot.crafting_ui.grid[k / 3][k % 3]);
            slot.crafting_ui.update_result();
        }
        PaperAt::Cursor => take_one(&mut slot.crafting_ui.cursor_item),
    }
}

/// Decision 9 — `seat` takes a copy of the Plan bound to the plaque at `cell`, under what it was `shown` when
/// its press began. In order: the seat may take one (`NotNow`); its own targeting ray, cast again along its view
/// with what it holds, reaches the cell first (`OutOfReach`); the cell is still a plaque (`NotThatBlock`) with
/// its lineage row (`NotKept`); the kept body ([`body_for`]); it and the row's mark are the ones shown (`LookAgain`); room for one more Plan (`NoRoom`); the price, where
/// "Free here" shown and one paper now is `LookAgain` and a price that fell is taken free; the paper
/// (`NoPaper`). Then the body is stored in the Plan store (`NotSaved` on failure), and only then is the paper
/// taken and the Plan put in the bag. Nothing changes unless every step passes.
pub fn take_local(
    world: &mut World,
    registry: &BlockRegistry,
    seat: Seat<'_>,
    cell: (i32, i32, i32),
    shown: Shown,
) -> Result<(), CopyRefusal> {
    if !seat.may_take() {
        return Err(CopyRefusal::NotNow);
    }
    let slot = seat.slot;
    let held = slot.inventory.hotbar_slot(slot.hotbar_slot).map(|s| &s.item);
    let reach = crate::game_loop::seat_reach(held);
    let target = [cell.0, cell.1, cell.2];
    if !crate::raycast::reaches(slot.player.eye_pos(), slot.camera.forward(), reach, world, registry, target) {
        return Err(CopyRefusal::OutOfReach);
    }
    if world.get_block(cell.0, cell.1, cell.2) != block::ARCHITECT_PLAQUE {
        return Err(CopyRefusal::NotThatBlock);
    }
    // No lineage row, no sale (decision 10; review of S6a, finding 4).
    if !world.architect_plaques.contains_key(&cell) {
        return Err(CopyRefusal::NotKept);
    }
    let body = body_for(world, cell)?;
    // S11b, S11-15 — the mark the window showed is part of the offer: another mark on the row since the press
    // began is another copy, so the seat looks again before anything is paid.
    let mark = world.architect_plaques.get(&cell).and_then(|p| p.mark);
    if crate::plan::marker(&body) != shown.marker || mark != shown.mark {
        return Err(CopyRefusal::LookAgain);
    }
    // Tier 3 S11 (T1, ruling R-H3b1-2) — the mark rides the item: the copy carries the plaque row's mark key.
    let body = with_plaque_mark(world, cell, body);
    if slot.inventory.free_slot_count() == 0 {
        return Err(CopyRefusal::NoRoom);
    }
    let free = crate::places::copy_is_free(world, cell.0, cell.2);
    if shown.free && !free {
        return Err(CopyRefusal::LookAgain);
    }
    let paper = if free { None } else { Some(paper_at(slot).ok_or(CopyRefusal::NoPaper)?) };
    if let Err(error) = crate::plan_store::remember_checked(&body, 0) {
        log::warn!("Could not store a plaque's Plan: {error}");
        return Err(CopyRefusal::NotSaved);
    }
    if let Some(at) = paper {
        debit(slot, at);
    }
    let left = slot.inventory.add_item(ItemStack { item: Item::Plan(Box::new(body)), count: 1 });
    debug_assert!(left.is_none(), "room was judged before payment");
    Ok(())
}

/// Tier 3 S11 (T1, T2; ruling R-H3b1-2) — a copy of the plaque at `cell`, `body` being the keep's (washed,
/// unmarked) body, as the seat holds it: carrying the plaque row's mark key when this world's `plan_marks` row
/// for that key signed this body's design (setting the key keeps the design hash: the keep's body is already
/// at the marked version; a version-1 body would change its design, so it stays unmarked). Otherwise unmarked.
///
/// S11b, S11-03 — a washed body's chain is rebuilt from design hashes as a file's is (`plan_wash::rebuild_chain`,
/// T3): the keep's links can hold the content hash of a typed title, which a copy outlives its plaque with (a
/// chest, a joiner's window, a later export). The ancestors paired are the ones this world vouches for on the
/// mark the copy carries (native: `plan_file::vouched_for`; the web reads no marks); an unmarked copy carries
/// none. A shipped award (a village's) holds no typed title and is handed out as it is kept.
pub(crate) fn with_plaque_mark(world: &World, cell: (i32, i32, i32), body: PlanData) -> PlanData {
    with_mark(world, world.architect_plaques.get(&cell).and_then(|p| p.mark), body)
}

/// [`with_plaque_mark`] for a mark key `key` wherever it was recorded: a plaque's row, or a Library shelf's.
pub(crate) fn with_mark(world: &World, key: Option<MarkKey>, body: PlanData) -> PlanData {
    let design = crate::plan_wash::design_hash(&body);
    let key = key.filter(|&key| {
        let mut marked = body.clone();
        marked.set_mark(key);
        let marked_design = crate::plan_wash::design_hash(&marked);
        marked_design == design && world.plan_tables.marks.get(&key).is_some_and(|row| row.design_hash == design)
    });
    let mut out = body;
    if crate::plan_wash::is_washed(&out) {
        #[cfg(not(target_arch = "wasm32"))]
        let ancestors = crate::plan_file::vouched_for(&design, key, &world.plan_tables).1;
        #[cfg(target_arch = "wasm32")]
        let ancestors: Vec<crate::plan_wash::Ancestor> = Vec::new();
        crate::plan_wash::rebuild_chain(&mut out, &ancestors);
        out = crate::plan_wash::washed(&out);
    }
    if let Some(key) = key {
        out.set_mark(key);
    }
    out
}

/// Tier 3 S6b-2 (§9, §R.3) — what a joined seat is handed for the kept body at a plaque: marked when this world
/// vouches for the plaque row's mark (`plan_file::vouched_for`: the row names this design and its signature checks
/// out), the canonical unmarked copy otherwise. A marked copy's body travels in file form exactly (no key); the key
/// and signature travel only in `incoming.mark`, and `admitted` is what `plan_file::admit` makes of it. `key` is the mark
/// recorded where the body is kept: a plaque's row, or a Library shelf's.
#[cfg(not(target_arch = "wasm32"))]
// Built once per read and moved straight into the send: boxing the marked variant buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum JoinedCopy {
    Unmarked(PlanData),
    Marked { incoming: crate::plan_file::Incoming, admitted: PlanData },
}

/// Tier 3 S6b-2 (§9, §R.4g) — what identifies a joined copy at preparation, every recheck and the take: the
/// marker of the body handed (admitted or canonical), a digest of the mark key and signature (`None` unmarked) and
/// a digest of the ordered ancestor rows. A change in any field is `Changed`.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct JoinedCopyId {
    pub marker: [u8; 32],
    pub mark: Option<[u8; 32]>,
    pub ancestry: [u8; 32],
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn joined_copy(world: &World, key: Option<MarkKey>, body: PlanData) -> JoinedCopy {
    let design = crate::plan_wash::design_hash(&body);
    if let (Some(mark), ancestors) = crate::plan_file::vouched_for(&design, key, &world.plan_tables) {
        let incoming =
            crate::plan_file::Incoming { plan: crate::plan_file::file_form(&body, &ancestors), mark: Some(mark), ancestors };
        if let Ok(admitted) = crate::plan_file::admit(incoming.clone())
            && admitted.mark.is_some()
        {
            return JoinedCopy::Marked { incoming, admitted: admitted.plan };
        }
    }
    JoinedCopy::Unmarked(canonical_copy(&body))
}

/// Both ends of packet 81 call this for a body just checked: a copy asked of a Library's shelf says so
/// (`PlanLicense::LibraryCopy`), so its holder cannot leave it as their own. The body on the wire never carries it.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn as_held(mut body: PlanData, from_shelf: bool) -> PlanData {
    if from_shelf {
        body.license = crate::plan::PlanLicense::LibraryCopy;
    }
    body
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn joined_copy_id(c: &JoinedCopy, from_shelf: bool) -> JoinedCopyId {
    let marker = |body: &PlanData| if from_shelf { crate::plan::marker(&as_held(body.clone(), true)) } else { crate::plan::marker(body) };
    match c {
        JoinedCopy::Unmarked(body) => JoinedCopyId { marker: marker(body), mark: None, ancestry: ancestry_digest(&[]) },
        JoinedCopy::Marked { incoming, admitted } => JoinedCopyId {
            marker: marker(admitted),
            mark: incoming.mark.as_ref().map(mark_digest),
            ancestry: ancestry_digest(&incoming.ancestors),
        },
    }
}

/// The mark and ancestry fields of [`joined_copy_id`] for a body of design `design` whose recorded mark is `key` now,
/// without building the copy: the live recheck's cheap form when the same kept body is still there (one
/// `vouched_for` and two hashes).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn joined_marks(world: &World, key: Option<MarkKey>, design: &[u8; 32]) -> (Option<[u8; 32]>, [u8; 32]) {
    match crate::plan_file::vouched_for(design, key, &world.plan_tables) {
        (Some(mark), ancestors) => (Some(mark_digest(&mark)), ancestry_digest(&ancestors)),
        (None, _) => (None, ancestry_digest(&[])),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn mark_digest(m: &crate::plan_mark::Mark) -> [u8; 32] {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    h.update(m.key.0);
    h.update(m.sig);
    h.finalize().into()
}

#[cfg(not(target_arch = "wasm32"))]
fn ancestry_digest(ancestors: &[crate::plan_wash::Ancestor]) -> [u8; 32] {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    h.update((ancestors.len() as u32).to_le_bytes());
    for a in ancestors {
        match a {
            None => h.update([0u8]),
            Some((design, mark)) => {
                h.update([1u8]);
                h.update(design);
                h.update(mark.key.0);
                h.update(mark.sig);
            }
        }
    }
    h.finalize().into()
}

/// Tier 3 S6b-2 (§9, §R.3) — the joined client's check of a marked copy: the body in file form exactly (checked
/// before `admit`, which normalises: a body that carries its key is not), admitted, its mark verified and its
/// marker the head's. `None` is "Look again", and nothing is written.
#[cfg(test)]
pub(crate) fn receive_marked(incoming: crate::plan_file::Incoming, head_marker: [u8; 32]) -> Option<PlanData> {
    receive_marked_rows(incoming, head_marker, false).map(|(plan, _)| plan)
}

/// [`receive_marked`], with the verified mark row the body came with (S6b-2 fix F1): its key, signature and
/// checked ancestors, so the copy's later upload is still marked (`plan_file::upload_body` vouches it from the
/// row the take records in the seat's tables).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn receive_marked_rows(
    incoming: crate::plan_file::Incoming,
    head_marker: [u8; 32],
    from_shelf: bool,
) -> Option<(PlanData, (crate::plan_mark::MarkKey, crate::plan_tables::MarkRow))> {
    if incoming.plan != crate::plan_file::file_form(&incoming.plan, &incoming.ancestors) {
        return None;
    }
    let admitted = crate::plan_file::admit(incoming).ok()?;
    let mark = admitted.mark?;
    let plan = as_held(admitted.plan, from_shelf);
    if crate::plan::marker(&plan) != head_marker {
        return None;
    }
    let row = crate::plan_tables::MarkRow { design_hash: crate::plan_wash::design_hash(&plan), sig: mark.sig, ancestors: admitted.ancestors };
    Some((plan, (mark.key, row)))
}

/// Tier 3 S6b-1 (O8) — the canonical UNMARKED copy of a kept body: what a joined seat is handed. A washed body's
/// chain is rebuilt with no ancestor paired (`plan_wash::rebuild_chain(.., &[])`), then washed again; an awarded
/// shipped body (a village plaque's) is handed as it is kept, as [`with_plaque_mark`] hands a body that is not
/// washed. Never marked and never a Master. Every link hash is a function of the body's own design hash and its
/// index (`plan_wash::link_hash`, `unpaired_link_hash`): nothing from a plaque row, a mark table, a file or the
/// joiner enters it, so the joiner can recompute it ([`is_canonical_copy`]). Idempotent.
// The host's read (`hosted_server::plan_body`) and the client's check; dead on the web, which joins nothing.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn canonical_copy(kept: &PlanData) -> PlanData {
    let mut copy = kept.clone();
    copy.mark = None;
    copy.marker = None;
    if crate::plan_wash::is_washed(&copy) {
        crate::plan_wash::rebuild_chain(&mut copy, &[]);
        copy = crate::plan_wash::washed(&copy);
    }
    copy
}

/// Tier 3 S6b-1 — is `body` a canonical unmarked copy, exactly as a host hands one ([`canonical_copy`])? No
/// marker, no mark, not a Master, a version this build reads (at most `plan::NEWEST_PLAN_VERSION`; soundness does
/// not check it), sound, and either its own canonical copy (washed, with the chain rebuilt from its own design
/// hash) or one of the awarded shipped forms. A joined client refuses any body that is not.
// The joined client's check (`plan_copy_client`); dead on the web, which joins nothing.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn is_canonical_copy(body: &PlanData) -> bool {
    body.marker.is_none()
        && body.mark.is_none()
        && !body.is_master
        && body.version <= crate::plan::NEWEST_PLAN_VERSION
        && crate::plan_wash::is_sound(body, crate::plan_wash::blocks())
        && ((crate::plan_wash::is_washed(body) && *body == canonical_copy(body))
            || crate::plan_wash::shipped_awards().contains_key(&crate::plan::marker(body)))
}

/// Test only — what an unmarked plaque whose kept award is `award` (a player's washed body) hands a seat (S11b,
/// S11-03): the award's chain rebuilt from design hashes with no ancestor paired, then washed again. Built
/// from the chain rule and the wash, not from [`with_plaque_mark`].
#[cfg(test)]
pub(crate) fn handed_unmarked(award: &PlanData) -> PlanData {
    let mut copy = award.clone();
    crate::plan_wash::rebuild_chain(&mut copy, &[]);
    crate::plan_wash::washed(&copy)
}

/// Decision 6 — the body bound to the plaque at `cell`, inflated and checked (decision 2): it must inflate
/// within 1 MiB with nothing after its stream, decode with no bytes left over, hash to its marker and be
/// keepable (sound and an award). A body that fails is dropped with every binding that names it, so a body
/// spoiled by hand never reaches a player as a Plan.
pub fn body_for(world: &mut World, cell: (i32, i32, i32)) -> Result<PlanData, CopyRefusal> {
    let marker = bound_marker(world, cell)?;
    let body = world.plan_keep.stored(&marker).and_then(|blob| checked(blob, marker));
    match body {
        Some(body) => Ok(body),
        None => {
            world.plan_keep.drop_body(&marker);
            Err(CopyRefusal::NotKept)
        }
    }
}

/// A stored blob as the Plan it must be, or `None`. The one check of a kept body: at use here, and at the
/// export funnel (`plan_keep_save::rewrite_for_export`).
pub(crate) fn checked(blob: &[u8], marker: [u8; 32]) -> Option<PlanData> {
    let max = crate::plan_wash::MAX_KEEPABLE_BYTES;
    let payload = crate::plan_keep::inflate_bounded(blob, max)?;
    // S11b G3b (H3) — the limit really kept (`bounded::decode`).
    let body: PlanData = crate::bounded::decode(&payload, max, crate::bounded::Trailing::Reject).ok()?;
    (body.marker.is_none()
        && crate::plan::marker(&body) == marker
        && crate::plan_wash::is_keepable(&body, crate::plan_wash::blocks()))
    .then_some(body)
}

#[cfg(test)]
mod tests;
