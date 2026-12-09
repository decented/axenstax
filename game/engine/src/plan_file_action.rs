//! Tier 3 S11 step H3b-2 (decisions 9, 10, 13; B §3.3) — the Plan file actions: "Save to file" on a Plan's
//! inspect window and "Open a Plan file" at a Drafting Table, each checked when it happens.
//!
//! A picker's request carries the seat, the world visit and the persona that asked ([`Ask`]). The OS dialog
//! can stay open for as long as the player likes, so its worker asks again ([`gate`]), **immediately before
//! any I/O**, under the household writers' lock: the game must still be in that world visit, the seat must
//! still be that persona, and the limit must still allow it ([`still_holds`]). A refusal reads nothing and
//! writes nothing (no file is created and none is overwritten). An opened file's bytes are asked once more
//! when they reach the game ([`open_bytes`]), so a result that arrives after the world or the persona changed
//! changes nothing; then they take the one admission path (`plan_file::decode`, `plan_file::admit`) and the
//! Drafting Table's own tail (`drafting::hold_admitted`: 1 Blueprint Paper, the bag, the mark's row, the folio).
//!
//! The two limits are independent: "Bring Plans in" ([`Limit::PlansIn`]) gates every incoming route (a file
//! open, and the `/import` command, checked before it reads: [`plans_in`]); "send Plans out"
//! ([`Limit::PlansOut`]) gates writes. Each way asks its own limit only.
//!
//! Native only; Android draws no file action (decision 13: there is no picker there).
#![cfg(not(target_arch = "wasm32"))]

use std::path::Path;
use std::sync::{Arc, Mutex};

use nostr::PublicKey;

use crate::admin::{AdminPaths, Household, HouseholdStore};
use crate::capability::{self, Limit, PlayerRef};
use crate::native_file_dialog::PlanGate;
use crate::persona_store::Owner;
use crate::plan::PlanData;
use crate::plan_copy::Seat;
use crate::world::World;

/// The limit "bring Plans in from files".
pub const NO_PLANS_IN: &str = "An admin of this computer has turned off bringing Plans in from files.";
/// The world visit the action was asked in has ended.
pub const LEFT_THAT_WORLD: &str = "You left that world, so nothing was done.";
/// The seat is another persona now (or signed out, or signed in).
pub const SOMEONE_ELSE_NOW: &str = "Someone else is signed in now, so nothing was done.";
/// The household could not be asked (its lock): fail closed.
pub const NOT_CHECKED: &str = "That couldn't be checked just now, so nothing was done.";
/// The Drafting Table's file action.
pub const OPEN_A_PLAN_FILE: &str = "Open a Plan file";
/// Said once a Plan file is written.
pub const SAVED_TO_FILE: &str = "Saved to a Plan file.";
/// Said once a Plan file is opened.
pub const OPENED_FROM_FILE: &str = "Opened from a Plan file.";
/// Said when an opened file's bytes reach the game and the seat is no longer at a Drafting Table (its window
/// closed, it walked out of reach, or the table is gone): nothing is paid or held (review m2).
pub const NOT_AT_THE_TABLE: &str = "You're not at the Drafting Table now, so nothing was done.";

/// Which way a Plan crosses a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    In,
    Out,
}

impl Way {
    /// The one limit this way asks (the two are independent).
    pub fn limit(self) -> Limit {
        match self {
            Way::In => Limit::PlansIn,
            Way::Out => Limit::PlansOut,
        }
    }

    fn refused(self) -> &'static str {
        match self {
            Way::In => NO_PLANS_IN,
            Way::Out => crate::join_rules::NO_PLANS_OUT,
        }
    }
}

/// Who asked, and where (decision 10): carried by the picker's request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub seat: usize,
    pub visit: u64,
    pub persona: Option<PublicKey>,
    /// S11b G3b (F1) — the sign-in generation the request was made under (seat 0's; see `persona_bound`).
    pub sign_in: u64,
    pub way: Way,
}

/// The game as it is now, as the worker sees it: the world visit (a new one at every world change), whether a
/// world is live, and the persona signed in (seat 0's; every other local seat has none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Here {
    pub visit: u64,
    pub live: bool,
    pub signed_in: Option<PublicKey>,
    /// S11b G3b (F1) — the sign-in generation now (`persona_bound::sign_in_now`, read before `signed_in`).
    pub sign_in: u64,
}

impl Here {
    /// The persona local seat `seat` plays as now.
    pub fn persona(&self, seat: usize) -> Option<PublicKey> {
        if seat == 0 { self.signed_in } else { None }
    }

    /// The request seat `seat` makes now.
    pub fn ask(&self, seat: usize, way: Way) -> Ask {
        Ask { seat, visit: self.visit, persona: self.persona(seat), sign_in: self.sign_in, way }
    }

    /// S11b G3b (F1) — seat `seat` as it is now: its persona and (seat 0) the sign-in.
    pub fn stamp(&self, seat: usize) -> crate::persona_bound::Stamp {
        crate::persona_bound::Stamp::of(seat, self.persona(seat).map(|pk| pk.to_bytes()), self.sign_in)
    }
}

impl Ask {
    /// S11b G3b (F1) — who asked: the seat's persona and (seat 0) the sign-in, as one value.
    pub fn stamp(&self) -> crate::persona_bound::Stamp {
        crate::persona_bound::Stamp::of(self.seat, self.persona.map(|pk| pk.to_bytes()), self.sign_in)
    }
}

/// [`Here`], shared between the game (which publishes it) and a picker's worker (which reads it at its I/O).
pub type Watch = Arc<Mutex<Here>>;

/// Whether `ask` still holds: the same world visit, still live; the seat still the persona that asked; and the
/// way's own limit still allowing that persona (a seat with no persona takes the machine-wide limits).
pub fn still_holds(ask: &Ask, here: &Here, household: &Household) -> Result<(), &'static str> {
    if !here.live || here.visit != ask.visit {
        return Err(LEFT_THAT_WORLD);
    }
    // S11b G3b (F1) — the persona AND the sign-in (`persona_bound::Stamp`): A, signed out, A again is someone
    // else now, even when no frame in between published the sign-out.
    if here.stamp(ask.seat) != ask.stamp() {
        return Err(SOMEONE_ELSE_NOW);
    }
    let me = ask.persona.map_or(PlayerRef::NoPersona, PlayerRef::Persona);
    if capability::allowed(household, &me, ask.way.limit()) { Ok(()) } else { Err(ask.way.refused()) }
}

/// The limit "bring Plans in from files" for `me` (the `/import` command asks it before it reads).
pub fn plans_in(household: &Household, me: Option<PublicKey>) -> Result<(), &'static str> {
    let me = me.map_or(PlayerRef::NoPersona, PlayerRef::Persona);
    if capability::allowed(household, &me, Limit::PlansIn) { Ok(()) } else { Err(NO_PLANS_IN) }
}

/// [`plans_in`] for local seat `seat` (seat 0 is the persona signed in; another seat plays as none) against
/// the household at `paths` as it is now (the `/import` command passes this machine's).
pub fn plans_in_at(seat: usize, paths: &AdminPaths) -> Result<(), &'static str> {
    let mut store = HouseholdStore::open(paths.clone());
    let me = if seat == 0 { signed_in_now() } else { None };
    plans_in(store.household(), me)
}

/// The persona signed in on this machine now.
pub fn signed_in_now() -> Option<PublicKey> {
    crate::save::current_owner_pubkey().and_then(|hex| PublicKey::from_hex(&hex).ok())
}

/// Decision 10 — the question a picker's worker asks immediately before its I/O: `ask` against what `watch`
/// says now, the persona signed in now ([`signed_in_now`], S11b S11-06) and the household at `paths` as it is then, under the household writers' lock, which it holds
/// while the I/O runs (a household change is ordered before or after it, never between). No lock, no I/O.
pub fn gate(ask: Ask, watch: Watch, paths: AdminPaths) -> PlanGate {
    gate_with(ask, watch, paths, None)
}

/// [`gate`], and (`named`, Tier 3 S14) the household's `NameTravels` for that persona under the same lock.
#[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
fn gate_with(ask: Ask, watch: Watch, paths: AdminPaths, named: Option<PublicKey>) -> PlanGate {
    Box::new(move |io| {
        let mut store = HouseholdStore::open(paths);
        store
            .under_writers_lock(|store| {
                let here = *watch.lock().unwrap_or_else(|e| e.into_inner());
                still_holds(&ask, &here, store.household())?;
                #[cfg(not(target_arch = "wasm32"))]
                if named.is_some_and(|persona| !crate::plan_name::may_name(store.household(), &persona)) {
                    return Err(crate::plan_name::NAMES_OFF);
                }
                // S11b (S11-06) — and the persona signed in now, not only as the game last published it: a
                // sign-out or a sign-in since that frame stops the I/O.
                // G3b (F1): and the sign-in generation now, read before the persona.
                let sign_in = crate::persona_bound::sign_in_now();
                still_holds(&ask, &Here { signed_in: signed_in_now(), sign_in, ..here }, store.household()).map(|()| io())
            })
            .unwrap_or(Err(NOT_CHECKED))
    })
}

/// Tier 3 S14 (review major) — [`gate`] for a named file: and the household's `NameTravels` for `persona`,
/// asked under the same writers' lock, so a grant revoked while the phone or the picker was open stops the write.
#[cfg(not(target_arch = "wasm32"))]
pub fn named_gate(ask: Ask, persona: PublicKey, watch: Watch, paths: AdminPaths) -> PlanGate {
    gate_with(ask, watch, paths, Some(persona))
}

/// Decision 10 — "Save to file" pressed for `plan`, held in `world`: asked now (`ask` against `here` and
/// `household`), then the file's bytes (`plan_file::encode`: no name, no key, no world), and the gate the
/// worker asks again at the write.
pub fn save_request(
    plan: &PlanData,
    world: &World,
    ask: Ask,
    here: &Here,
    household: &Household,
    watch: Watch,
    paths: AdminPaths,
) -> Result<(Vec<u8>, PlanGate), &'static str> {
    debug_assert_eq!(ask.way, Way::Out);
    still_holds(&ask, here, household)?;
    let bytes = crate::plan_file::encode(plan, &world.plan_tables).map_err(|r| r.words())?;
    Ok((bytes, gate(ask, watch, paths)))
}

/// Decision 10 — "Open a Plan file" pressed: asked now, and the gate the worker asks again at the read.
pub fn open_request(ask: Ask, here: &Here, household: &Household, watch: Watch, paths: AdminPaths) -> Result<PlanGate, &'static str> {
    debug_assert_eq!(ask.way, Way::In);
    still_holds(&ask, here, household)?;
    Ok(gate(ask, watch, paths))
}

/// Decisions 9 and 10 — the picked file's `read` reaches the game: `ask` asked once more against `here` and
/// `household` (a result that arrives after the world or the persona changed, or after the limit was turned
/// off, changes nothing), and refused unless the seat is still at `table` (the cell its Drafting Table window
/// is open on, if any: `drafting::table_at_hand`, review m2), all before payment; then decoded and admitted
/// (the one path), then held through the Drafting Table's tail for `seat`, whose stores are `owner` under
/// `root`. Returns the Plan as held, or what to say.
#[allow(clippy::too_many_arguments)]
pub fn open_bytes(
    world: &mut World,
    seat: Seat<'_>,
    table: Option<(i32, i32, i32)>,
    read: Result<Vec<u8>, crate::plan_file::FileRefusal>,
    ask: &Ask,
    here: &Here,
    household: &Household,
    outside: &crate::plans_from_outside::Outside,
    root: &Path,
    owner: Owner,
) -> Result<PlanData, &'static str> {
    debug_assert_eq!(ask.way, Way::In);
    if seat.index != ask.seat {
        return Err(SOMEONE_ELSE_NOW);
    }
    still_holds(ask, here, household)?;
    // Review m2 — the seat is still at the table its window is open on, by the rule that closes the window.
    if !table.is_some_and(|cell| crate::drafting::table_at_hand(world, seat.slot, cell)) {
        return Err(NOT_AT_THE_TABLE);
    }
    let incoming = crate::plan_file::decode(&read.map_err(|r| r.words())?).map_err(|r| r.words())?;
    // Review m5 — the file keeps its Plan's develop state (it is not text), and so does the Plan it opens: a
    // Latent Plan saved to a file does not skip developing. Admission washes it, as a folio draw's.
    let develop_state = incoming.plan.develop_state;
    let mut admitted = crate::plan_file::admit(incoming).map_err(|r| r.words())?;
    admitted.plan.develop_state = develop_state;
    crate::drafting::hold_admitted(world, seat, admitted, outside, root, owner).map_err(|r| r.words())
}

/// S11b (S11-07) — the picked file's `read` reaches the game for local seat `ask.seat`: [`open_bytes`], kept in
/// the stores (the folio) of the persona `here` says the seat plays as, the one just checked.
#[allow(clippy::too_many_arguments)]
pub fn open_picked(
    world: &mut World,
    seat: Seat<'_>,
    table: Option<(i32, i32, i32)>,
    read: Result<Vec<u8>, crate::plan_file::FileRefusal>,
    ask: &Ask,
    here: &Here,
    household: &Household,
    outside: &crate::plans_from_outside::Outside,
    root: &Path,
) -> Result<PlanData, &'static str> {
    let owner = here.persona(ask.seat).map_or(Owner::SignedOut, |pk| Owner::Persona(pk.to_bytes()));
    open_bytes(world, seat, table, read, ask, here, household, outside, root, owner)
}
