//! A joiner's item actions — eating and sleeping — decided by the server
//! (C2a, protocol v73, Spec 04 §4.2f).
//!
//! The server runs every joiner's hunger (its metabolism, in
//! `GameServer::tick`), so what changes hunger or heals the body is the
//! server's too. A joined client sends an `ItemAction` instead of eating or
//! sleeping itself; the server judges it here and answers with an
//! `ItemActionOutcome`:
//! - **Eat**: the claimed food must be food, the body alive and hungry or
//!   hurt, and the server's eating cooldown (nearly) spent. Accepted, the food is taken
//!   from the server's shadow of the joiner's inventory (a shortfall is
//!   log-only, as for D2b's interactions) and the body is fed and healed by
//!   the single-player rule ([`eat`]); the client takes the food it claimed.
//! - **Sleep**: a bed in reach of the server body, at night by the server's
//!   clock ([`is_night`], the rule the client's bed uses), once a night
//!   ([`NightCalendar`]). Accepted, the server sets the spawn point it
//!   respawns the joiner at ([`bed_spawn`]) and heals the body to full;
//!   hunger is left alone. A joiner's sleep never skips the night: the clock
//!   is the host's (until D4).
//!
//! - **Craft** (C2b, v74): retired in v75 (C3a-2a). The craft is the
//!   window's result click, mirrored as a window op (`window_ops`) by the
//!   same rule the client runs, the table's reach included
//!   (`window::ClickCtx::table_present`); an `ItemAction::Craft` is ignored
//!   and tallied.
//! - **Drop** (C2b, fire-and-forget): the claimed item, taken from the shadow
//!   (log-only), becomes a real ground item thrown from the server body
//!   ([`serve_drop`]), paced by a token bucket ([`DropBucket`]).
//!
//! - **UseBlock** (C3b-2, v79): a right-click on a composter, drying rack,
//!   campfire, item frame or bee hive. The rules are `block_use` (shared
//!   with single-player); the server applies them to its real block entity
//!   in `HostedServer::serve_block_use`, and refuses with the block-use
//!   notes below (`OutOfReach` … `FireFull`).
//! - **Attach / Detach** (C3c-3b, v84): paint wallpaper or lay blank paper
//!   on a face, and peel it off, by the shared rule
//!   (`blueprint_attach::attach_rule`) on the server's world
//!   (`HostedServer::serve_attach` / `serve_detach`); refusals add
//!   `FaceCovered` and `NotAFloor`.
//!
//! Pure rules first (unit-tested here), then the server-side steps that
//! apply them to a [`ServerPlayer`]. `hosted_server` holds only the dispatch
//! and the shadow / outcome glue.

use glam::Vec3;

use crate::block::{self, BlockId};
use crate::combat::PlayerCombat;
use crate::item::{Item, ItemStack};
use crate::server::ServerPlayer;
use crate::world::World;

/// The cooldown after eating, in fixed 20 Hz ticks (0.8 s). Every path counts
/// it in ticks, never frames: single-player and a host's own slots arm
/// `PlayerSlot::eat_cooldown` and decrement it in the fixed-tick `tick()`, a
/// joined client does the same before it asks, and the server counts its own
/// (`ServerPlayer::eat_cooldown`, once per `GameServer::tick`) between two
/// eats of one joiner. C2a verify M1: the first cut counted the client's in
/// frames (`place_cooldown`) and the server's in ticks, so an honest joiner
/// at 60 fps was refused two bites in three.
///
/// The block on PLACING and PLANTING after a bite is counted in the same ticks
/// (C2b verify M2): the right-click chain's place and plant arms wait on
/// `PlayerSlot::biting` while `eat_cooldown` runs, so it is 0.8 s at 20 ticks
/// a second whatever the frame rate, below 20 fps included (it was 16 frames:
/// 1.07 s at 15 fps, 0.27 s at 60). C3a-fix-2 D-L1: nothing else waits on it,
/// so a door, chest, table, bed or mob answers right after a bite. A held
/// right-click with food in hand between bites is swallowed
/// (`health_sync::eat_click`), never passed on to plant, open or sleep.
pub const EAT_COOLDOWN_TICKS: u32 = 16;

/// How many ticks early the server accepts an eat: it takes one once its
/// cooldown is down to this, so two accepted eats are at least
/// `EAT_COOLDOWN_TICKS - EAT_JITTER_SLACK_TICKS` = 12 ticks apart. Why: a
/// client spaces its requests 16 *client* ticks apart, but the server sees
/// them with arrival skew (a hitch bunches packets; a stall delays one and
/// not the next), so two requests sent 16 ticks apart can arrive 13 ticks
/// apart. The cooldown is a rate limit only: an accepted eat takes its food
/// from the server's shadow of the inventory either way, so the slack buys no
/// free food, just a slightly faster bite than the client's own pace.
pub const EAT_JITTER_SLACK_TICKS: u32 = 4;

/// What the client is told about an item action (`ItemActionOutcome.note`).
/// Wire-stable codes, append only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemNote {
    None = 0,
    /// Eat refused: hunger and health are both full.
    NotHungry = 1,
    /// Eat refused: the claimed item isn't food.
    NotFood = 2,
    /// Eat refused: inside the server's eating cooldown. Silent (no toast):
    /// the client paces itself, so this only follows arrival skew. C3c-2 —
    /// also a `Shoot` inside the weapon's cooldown (`shot::SHOT_COOLDOWN_TICKS`
    /// less `shot::SHOT_JITTER_TICKS`).
    TooSoon = 3,
    /// Refused: the body is dead or not in the world.
    NotNow = 4,
    /// Sleep refused: it is day by the server's clock.
    NotNight = 5,
    /// Sleep refused: this joiner already slept this night.
    SleptTonight = 6,
    /// Sleep refused: the bed is out of the server body's reach.
    BedTooFar = 7,
    /// Sleep refused: the cell holds no bed on the server.
    NotABed = 8,
    /// C3b-2 (v79) — a block use refused: the block is beyond the server
    /// body's reach.
    OutOfReach = 9,
    /// C3b-2 — a block use refused: the play mode or a plot the joiner
    /// doesn't own forbids touching it.
    NotHere = 10,
    /// C3b-2 — a block use refused: the cell holds no composter, drying
    /// rack, campfire, item frame or hive on the server.
    NotThatBlock = 11,
    /// C3b-2 — a block use did nothing: nothing to collect, nothing to put
    /// in, or an item it doesn't take. Silent, as single-player's click is.
    /// C3b-2-fix (M2) — also a use whose take the server's copy of the
    /// joiner's window can't cover, past the believed bound
    /// (`window_ops::believe_pay`): the server takes nothing it can't believe.
    NothingToTake = 12,
    /// C3b-2 — a log for a drying rack with every slot taken.
    RackFull = 13,
    /// C3b-2 — an empty hand on a drying rack with nothing seasoned yet (the
    /// client adds the progress from its view of the rack).
    NotReady = 14,
    /// C3b-2 — a bucket or shears on a hive with no honey.
    HiveEmpty = 15,
    /// C3b-2 — anything but a bucket or shears on a hive with honey.
    HiveNeedsTool = 16,
    /// C3b-2 — raw food for a campfire with every cooking slot taken.
    FireFull = 17,
    /// C3b-2 — single-player only: what the use would give doesn't fit the
    /// inventory, so it stays (a seasoned log back on the rack, cooked food
    /// on the fire). The server never sends it: a joiner is given the whole
    /// stack and what doesn't fit comes back to the world as a ground item
    /// (`ItemAction::GrantUnfit`, the C2b-fix BRIDGE until C3d).
    InventoryFull = 18,
    /// C3c-2 (v81) — a `Shoot` refused: no arrow (bow) or rubber ball
    /// (slingshot) the server's copy of the window holds or can believe
    /// (`window_ops::believe_pay`). Silent, as single-player's bow click with
    /// no arrow is.
    NoAmmo = 19,
    /// C3c-2 — a `PlaceCart` refused: a cart already stands on that rail.
    CartHere = 20,
    /// C3c-2 — a `Cast` refused: no water along the cast.
    NoWater = 21,
    /// C3c-2 — a `Reel` before the bite: nothing caught, nothing spent.
    NothingBit = 22,
    /// C3c-2 — a `Reel` with no cast recorded on the server. Silent.
    NoLine = 23,
    /// C3c-2 — flint and steel or the Magnesium Firestarter on an unlit
    /// campfire with no fuel: it doesn't light. Flint and steel still wears
    /// (an ACCEPTED outcome carrying this note); the Firestarter's is a
    /// refusal.
    NeedsFuel = 24,
    /// C3c-2 — a stick's friction on an unlit campfire with no fuel: refused,
    /// the stick is kept.
    FrictionNeedsFuel = 25,
    /// C3c-2 — a stick's friction missed its roll: the stick is spent all the
    /// same (an ACCEPTED outcome carrying this note).
    NotDryEnough = 26,
    /// C3c-3b (v84) — an `Attach` refused: that face already carries
    /// wallpaper or paper.
    FaceCovered = 27,
    /// C3c-3b — an `Attach` of blank Blueprint Paper on a face that isn't a
    /// floor's Top: blank paper only lies flat.
    NotAFloor = 28,
    /// Living world S3 (v97) — a Feast Table used with no guest within reach.
    /// Nothing is taken. The toast is `feast::NEEDS_GUESTS_TOAST`.
    NeedsGuests = 29,
    /// Living world S3 — a Feast Table used with an empty hand. Nothing happens.
    NothingToShare = 30,
    /// Living world S1 — a Feast Table used with a stack that is not food or
    /// holds fewer than four. Nothing happens. An unknown code reads as
    /// nothing to an older client (no protocol bump).
    NeedsFood = 31,
    /// Living world S1 — a Feast Table used in a column that has already
    /// feasted today. Nothing happens.
    FeastedToday = 32,
    /// Tier 3 S2 (v103) — a Welcome refused, whatever the reason (T §7.3): standing is off, no
    /// standing Place's Hearth at the cell, the asker no member or out of reach, or the token
    /// names no present guest now. The one note: "That traveller isn't here now.". It is shown in
    /// the Hearth window, not as a toast.
    NoSuchGuest = 33,
    /// Tier 3 S6b-1 (v111) — a `PlanCopy` refused because it no longer matches what the read showed:
    /// no live offer for it (none, spent, too old, another attachment or life), the plaque or its Plan
    /// changed, or the price rose. Nothing is paid. Shown in the plaque window ("This changed while
    /// you were looking. Look again."), not as a toast. Tier 3 S9-9 (v113) reuses it with the same
    /// meaning: an `ItemAction::Work` op whose `opening` or `offer` is not the seat's open view's.
    LookAgain = 34,
    /// Tier 3 S9-9 (v113) — Great Works are asleep on this host (`--no-lend`), so a joined Cornerstone, Keystone,
    /// `Pick` or `BuildStage` does nothing. Until v121 every host answered a joined `Pick` or `BuildStage` with it.
    NotYet = 35,
    /// Tier 3 S9-9 (v113) — a joined `RaiseAgain` (call 7: a raised Work is not raised again).
    NotAgain = 36,
    /// Tier 3 S9-9 (v113) — a thanks from a giver who has left theirs.
    AlreadyThanked = 37,
    /// Tier 3 S9-9 (v113) — a Ribbon that cannot hang there (or has no thanks behind it).
    NoRibbonHere = 38,
    /// Tier 3 S9-9 (v113) — the Work's record has no room for it.
    NoRoomToRecord = 39,
    /// Tier 3 S9-9 (v113) — a keyless joiner's op that needs a signed-in person.
    SignInToHelp = 40,
    /// Tier 3 S9-9 (v113) — a hold on a Work that is not in its Raise.
    NotRaising = 41,
    /// Tier 3 S6b-2 (v114) — a joined auto-build whose quoted blocks the seat's window does not hold.
    NeedsMaterials = 42,
    /// Tier 3 S6b-2 (v114) — the starter already has `BUILDS_PER_KEY` unfinished joined builds.
    TooManyBuilds = 43,
    /// Tier 3 S6b-2 (v114) — a joined auto-build needs a signed-in person (O-B16).
    SignInToBuild = 44,
    /// Tier 3 S6b-2 (v114) — the world's author table has no room to record the builder.
    NoRoomForBuilder = 45,
    /// v121 — a Keystone into a Great Work's socket from a person who has set theirs, with no villager hand ready.
    SomeoneElseSets = 46,
    /// v121 — a Keystone into a socket that holds something else.
    ClearSocket = 47,
    /// v121 — the world could not be saved, so a drawing taken down was put back on its Library's shelf.
    DrawingStays = 48,
    /// v121 — a drawing on a Library's shelf that someone else left.
    NotYourDrawing = 49,
    /// v121 — a shelf asked again too soon.
    InAMoment = 50,
}

impl ItemNote {
    pub fn to_wire(self) -> u8 {
        self as u8
    }

    /// An unknown code (a newer server) reads as nothing.
    pub fn from_wire(code: u8) -> Self {
        use ItemNote::*;
        match code {
            1 => NotHungry,
            2 => NotFood,
            3 => TooSoon,
            4 => NotNow,
            5 => NotNight,
            6 => SleptTonight,
            7 => BedTooFar,
            8 => NotABed,
            9 => OutOfReach,
            10 => NotHere,
            11 => NotThatBlock,
            12 => NothingToTake,
            13 => RackFull,
            14 => NotReady,
            15 => HiveEmpty,
            16 => HiveNeedsTool,
            17 => FireFull,
            18 => InventoryFull,
            19 => NoAmmo,
            20 => CartHere,
            21 => NoWater,
            22 => NothingBit,
            23 => NoLine,
            24 => NeedsFuel,
            25 => FrictionNeedsFuel,
            26 => NotDryEnough,
            27 => FaceCovered,
            28 => NotAFloor,
            29 => NeedsGuests,
            30 => NothingToShare,
            31 => NeedsFood,
            32 => FeastedToday,
            33 => NoSuchGuest,
            34 => LookAgain,
            35 => NotYet,
            36 => NotAgain,
            37 => AlreadyThanked,
            38 => NoRibbonHere,
            39 => NoRoomToRecord,
            40 => SignInToHelp,
            41 => NotRaising,
            42 => NeedsMaterials,
            43 => TooManyBuilds,
            44 => SignInToBuild,
            45 => NoRoomForBuilder,
            46 => SomeoneElseSets,
            47 => ClearSocket,
            48 => DrawingStays,
            49 => NotYourDrawing,
            50 => InAMoment,
            _ => None,
        }
    }

    /// The toast a refusal shows (UK English), if any.
    pub fn toast(self) -> Option<&'static str> {
        use ItemNote::*;
        match self {
            None | NotNow | TooSoon | NothingToTake | NoAmmo | NoLine | NoSuchGuest | LookAgain => Option::None,
            NotYet => Some(crate::works::pick::ASLEEP_LINE),
            NotAgain => Some("This Work has been raised. It is not raised again."),
            AlreadyThanked => Some("You have left your thanks for this Work."),
            NoRibbonHere => Some("The ribbon can't hang there."),
            NoRoomToRecord => Some(crate::works::table::NO_ROOM_AT_THE_PLAQUE),
            SignInToHelp => Some(crate::works::sockets::SIGN_IN),
            SomeoneElseSets => Some(crate::works::sockets::SOMEONE_ELSE),
            ClearSocket => Some(crate::works::sockets::CLEAR_SOCKET),
            DrawingStays => Some(crate::works::library_shelf::STILL_HERE),
            InAMoment => Some("Try again in a moment."),
            NotYourDrawing => Some(crate::works::library_shelf::ShelfRefusal::NotAllowed.words()),
            NotRaising => Some("This Work isn't being raised now."),
            NeedsMaterials => Some("You don't have the blocks this build needs."),
            TooManyBuilds => Some("You have two builds going here. Let one finish first."),
            SignInToBuild => Some("Sign in to build in someone else's world."),
            NoRoomForBuilder => Some("This world can't record another builder."),
            NotHungry => Some("You're not hungry."),
            NotFood => Some("You can't eat that."),
            NotNight => Some("You can only sleep at night."),
            SleptTonight => Some("You've already slept tonight."),
            BedTooFar => Some("That bed is too far away."),
            NotABed => Some("There's no bed there."),
            OutOfReach => Some("That's too far away."),
            NotHere => Some("You can't use that here."),
            NotThatBlock => Some("There's nothing to use there."),
            RackFull => Some("Rack full"),
            NotReady => Some("Not ready yet"),
            HiveEmpty => Some("The hive has no honey yet — bees fill it over time."),
            HiveNeedsTool => Some("Use a Bucket (honey) or Shears (honeycomb) on the hive."),
            FireFull => Some("There's no room on the fire."),
            InventoryFull => Some("Inventory full"),
            CartHere => Some("There's already a cart there."),
            NoWater => Some("Aim at water to fish."),
            NothingBit => Some("You reeled in early — nothing bit."),
            NeedsFuel => Some("The campfire needs fuel first."),
            FrictionNeedsFuel => Some("Add fuel first (wood), then strike to light."),
            NotDryEnough => Some("The stick wasn't dry enough."),
            FaceCovered => Some("That face is already covered."),
            NotAFloor => Some("Blank paper only lies flat on a floor."),
            NeedsGuests => Some(crate::feast::NEEDS_GUESTS_TOAST),
            NothingToShare => Some(crate::feast::NOTHING_TO_SHARE_TOAST),
            NeedsFood => Some(crate::feast::NEEDS_FOOD_TOAST),
            FeastedToday => Some(crate::feast::FEASTED_TODAY_TOAST),
        }
    }
}

/// The toast an accepted sleep shows a joiner: the spawn point is set and
/// the body healed, but the night goes on (the clock is the host's).
pub const RESTED_TOAST: &str = "You feel rested. Spawn point set.";

// ─── Eating ─────────────────────────────────────────────────────────────────

/// May a body eat `held` now? `alive` is whether it is in the world and
/// alive; `cooldown_left` the ticks left of its eating cooldown, of which
/// [`EAT_JITTER_SLACK_TICKS`] are forgiven. Returns the food's value
/// (`Item::food_value`), or why not.
pub fn judge_eat(
    alive: bool,
    held: Option<&Item>,
    combat: &PlayerCombat,
    cooldown_left: u32,
) -> Result<f32, ItemNote> {
    if !alive {
        return Err(ItemNote::NotNow);
    }
    if cooldown_left > EAT_JITTER_SLACK_TICKS {
        return Err(ItemNote::TooSoon);
    }
    let Some(value) = held.and_then(Item::food_value) else {
        return Err(ItemNote::NotFood);
    };
    if combat.hunger >= combat.max_hunger && combat.health >= combat.max_health {
        return Err(ItemNote::NotHungry);
    }
    Ok(value)
}

/// What a food worth `value` is worth to a body that is `fed` (T §6.1: it stands in a place whose
/// Food is Plentiful): `ceil(value * 1.5)`; otherwise `value` itself.
pub fn food_worth(value: f32, fed: bool) -> f32 {
    if fed { (value * 1.5).ceil() } else { value }
}

/// What eating a food worth `value` does to a body: heals `food_worth(value, fed)` HP and
/// feeds as many hunger points (one number drives both), and poisons it for
/// `poison` ticks (`Item::eat_poison_ticks`, 0 for every food today). The
/// one rule: single-player's right-click and the server's accepted `Eat`. `fed`: the body
/// stands in a fed place (`places::boons_at`), so the food fills more.
pub fn eat(combat: &mut PlayerCombat, value: f32, poison: u32, fed: bool) {
    let value = food_worth(value, fed);
    combat.heal(value);
    combat.feed(value as u8);
    if poison > 0 {
        combat.apply_poison(poison);
    }
}

// ─── Sleeping ───────────────────────────────────────────────────────────────

/// The sky brightness below which it is night (`camera::compute_sun`).
const NIGHT_BRIGHTNESS: f32 = 0.3;

/// Is it night — when a bed can be slept in — at `world_time` on `world`,
/// its time lock applied (day-locked: never; night-locked: always)? The one
/// rule both sides call: the client's bed and the server's `Sleep`.
pub fn is_night(world: &World, world_time: u32) -> bool {
    is_night_at(world.effective_world_time(world_time))
}

fn is_night_at(world_time: u32) -> bool {
    crate::camera::compute_sun(world_time).1 < NIGHT_BRIGHTNESS
}

/// Where a body put to bed at `bed` stands up: on top of it, centred — the
/// spawn point a sleep sets on both sides.
pub fn bed_spawn(bed: [i32; 3]) -> Vec3 {
    Vec3::new(bed[0] as f32 + 0.5, bed[1] as f32 + 1.0, bed[2] as f32 + 0.5)
}

/// The server's count of nights, for "once a night" (C2a). `world_time` is
/// cyclic and can jump (the host's own sleep sets it to morning, `/time`),
/// so a night is counted at its dusk: each tick the server shows this its
/// raw clock, and the clock passing from day into night starts the next
/// night. Raw, not time-locked: a night-locked world's beds are always
/// usable ([`is_night`]), and its raw cycle still counts nights, so a joiner
/// sleeps there once a cycle. Saved with the world (`sim_clock::SavedClock`);
/// a world without a saved clock starts at night 0 under a new calendar id,
/// which is what makes a joiner's saved night number mean nothing there.
#[derive(Clone, Copy, Debug, Default)]
pub struct NightCalendar {
    nights: u32,
    was_night: Option<bool>,
}

impl NightCalendar {
    /// The raw clock reads `world_time` this tick.
    pub fn observe(&mut self, world_time: u32) {
        let night = is_night_at(world_time);
        if self.was_night == Some(false) && night {
            self.nights = self.nights.wrapping_add(1);
        }
        self.was_night = Some(night);
    }

    /// The night it is (or, by day, the last one).
    pub fn tonight(&self) -> u32 {
        self.nights
    }

    /// As a save carries it.
    pub fn saved(&self) -> (u32, Option<bool>) {
        (self.nights, self.was_night)
    }

    /// Back from a save.
    pub fn from_saved(nights: u32, was_night: Option<bool>) -> Self {
        Self { nights, was_night }
    }
}

/// May a body sleep in the bed at a cell holding `block_there`? `alive`: in
/// the world and alive; `in_reach`: the bed is within the server body's
/// block reach; `night`: [`is_night`] by the server's clock; `tonight`: the
/// [`NightCalendar`]'s night; `slept`: the night this body last slept.
pub fn judge_sleep(
    alive: bool,
    block_there: BlockId,
    in_reach: bool,
    night: bool,
    tonight: u32,
    slept: Option<u32>,
) -> Result<(), ItemNote> {
    if !alive {
        return Err(ItemNote::NotNow);
    }
    if block_there != block::BED {
        return Err(ItemNote::NotABed);
    }
    if !in_reach {
        return Err(ItemNote::BedTooFar);
    }
    if !night {
        return Err(ItemNote::NotNight);
    }
    if slept == Some(tonight) {
        return Err(ItemNote::SleptTonight);
    }
    Ok(())
}

/// Is the bed at `bed` within the block reach of a joiner's server body (eye
/// at `eye`)? [`cell_in_reach`].
pub fn bed_in_reach(eye: Vec3, bed: [i32; 3]) -> bool {
    cell_in_reach(eye, bed)
}

/// Is the block at `cell` within the block reach of a joiner's server body
/// (eye at `eye`)? The reach a joiner's block edit gets, measured to the
/// cell's centre (the held item is the client's word, so no reach bonus).
/// One rule for a bed (C2a) and a crafting table (C2b).
pub fn cell_in_reach(eye: Vec3, cell: [i32; 3]) -> bool {
    let centre = Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 + 0.5, cell[2] as f32 + 0.5);
    crate::hosted_server::block_change_within_reach((centre - eye).length_squared(), 0, 0, true)
}

/// [`cell_in_reach`] with `slack` more blocks of reach (C3a-fix-2 B-L2: the
/// server's table verdict).
pub fn cell_in_reach_with(eye: Vec3, cell: [i32; 3], slack: f32) -> bool {
    if slack == 0.0 {
        return cell_in_reach(eye, cell);
    }
    let centre = Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 + 0.5, cell[2] as f32 + 0.5);
    let dist = ((centre - eye).length() - slack).max(0.0);
    crate::hosted_server::block_change_within_reach(dist * dist, 0, 0, true)
}

// ─── Dropping (C2b) ─────────────────────────────────────────────────────────

/// The fewest ticks between two Q-drops on a joined client, and the
/// interval the server's [`DropBucket`] refills a token at. Q is
/// edge-triggered (one drop per press, never a key repeat), so before C2b a
/// client had no drop interval at all.
pub const DROP_INTERVAL_TICKS: u64 = 4;

/// The drops a [`DropBucket`] holds when full: two drops a client sent
/// [`DROP_INTERVAL_TICKS`] apart can arrive in one tick after jitter.
pub const DROP_BUCKET_CAPACITY: u8 = 2;

/// C3b-fix-b (A-M1) — the longest silence (server ticks) a catch-up is
/// credited for: three seconds of stall, as long as an honest hitch lasts.
pub const MAX_CREDITED_SILENCE_TICKS: u64 = 60;

/// The server's pacing of one joiner's Q-drops: a token bucket of
/// [`DROP_BUCKET_CAPACITY`], refilled one per [`DROP_INTERVAL_TICKS`]. A
/// drop that finds it empty waits in the client's inbound queue (with
/// everything sent after it) until a token is back; it is never refused or
/// dropped. Refilled lazily from the server's tick counter, and (C2b verify
/// M4) in CLIENT time too: while a client's backlog is being replayed, each
/// new `ClientInput` read is one client tick and credits a quarter of a token
/// ([`DropBucket::credit_client_input`]), so a catch-up after a stall isn't
/// slowed to real time.
///
/// C3a-fix-2 (D-M1) — the client-time credit is HONEST: an input earns it only
/// when its tick advances past the last one credited, and the total is capped
/// at the server ticks the client was actually silent before the backlog
/// arrived ([`DropBucket::note_inbound`]). A standing backlog of replayed
/// or stale inputs earns nothing, and a client that never goes silent earns
/// nothing: at most one quarter-token per silent tick, which is the honest
/// rate.
///
/// C3b-fix-b (A-M1) — and it is not banked: each new silence REPLACES the
/// last allowance (a client silent every other tick for an hour holds one
/// tick of credit, not 36,000), the silence is capped at
/// [`MAX_CREDITED_SILENCE_TICKS`], the ticks server time already refilled
/// during it are taken off (they were credited once by the clock), and a tick
/// that is not a catch-up forfeits what is left
/// ([`DropBucket::note_not_catching_up`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropBucket {
    tokens: u8,
    /// The tick the bucket last refilled at (or was last full at).
    since: u64,
    /// Client-time credit toward the next token, in quarter-tokens (one per
    /// new `ClientInput` read in a catch-up; [`DROP_INTERVAL_TICKS`] make a
    /// token).
    quarters: u8,
    /// The server tick this client last had anything waiting to be read at;
    /// `None` before the first.
    last_read: Option<u64>,
    /// Client ticks of credit still allowed: the server ticks this client was
    /// silent (nothing waiting) before its latest packets arrived, less the
    /// ticks server time already refilled, at most
    /// [`MAX_CREDITED_SILENCE_TICKS`]. Replaced at each tick with packets
    /// waiting ([`DropBucket::note_inbound`]), never summed.
    allowance: u64,
    /// The highest client input tick credited so far.
    last_credited: u64,
}

/// Keep slice 2b — a bucket's whole state, as an authority checkpoint carries it.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) type DropBucketParts = (u8, u64, u8, Option<u64>, u64, u64);

#[cfg(not(target_arch = "wasm32"))]
impl DropBucket {
    pub(crate) fn to_parts(self) -> DropBucketParts {
        (self.tokens, self.since, self.quarters, self.last_read, self.allowance, self.last_credited)
    }

    pub(crate) fn from_parts((tokens, since, quarters, last_read, allowance, last_credited): DropBucketParts) -> Self {
        Self { tokens, since, quarters, last_read, allowance, last_credited }
    }
}

impl Default for DropBucket {
    fn default() -> Self {
        DropBucket {
            tokens: DROP_BUCKET_CAPACITY,
            since: 0,
            quarters: 0,
            last_read: None,
            allowance: 0,
            last_credited: 0,
        }
    }
}

impl DropBucket {
    /// The tokens it holds at tick `now`, and the tick they were counted to.
    fn level(&self, now: u64) -> (u8, u64) {
        let refills = now.saturating_sub(self.since) / DROP_INTERVAL_TICKS;
        let tokens = u64::from(self.tokens).saturating_add(refills);
        if tokens >= u64::from(DROP_BUCKET_CAPACITY) {
            (DROP_BUCKET_CAPACITY, now)
        } else {
            (tokens as u8, self.since + refills * DROP_INTERVAL_TICKS)
        }
    }

    /// D-M1 — note that this client has packets waiting at server tick `now`
    /// (once per tick, before they are read, whatever they are and however
    /// many the tick's budget reads): the ticks since the previous such tick
    /// were silence, and are what a later backlog may be credited for
    /// ([`Self::credit_client_input`]). A tick on which the client's own Drop
    /// holds the head of its queue still counts as waiting: that is the
    /// client's backlog, not silence.
    ///
    /// C3b-fix-b (A-M1) — the allowance is the silence just ended and no
    /// more: a new silence REPLACES the last allowance (never adds to it), is
    /// capped at [`MAX_CREDITED_SILENCE_TICKS`], and has the ticks the clock
    /// already refilled during it taken off (`level(now)` against
    /// `level(last)`, [`DROP_INTERVAL_TICKS`] a token): the same silent ticks
    /// were credited once by server time. Ticks that follow with no silence
    /// leave it alone, so a catch-up spends it over as many ticks as the
    /// backlog takes to read.
    pub fn note_inbound(&mut self, now: u64) {
        let Some(last) = self.last_read else {
            self.last_read = Some(now);
            return;
        };
        let silence = now.saturating_sub(last).saturating_sub(1).min(MAX_CREDITED_SILENCE_TICKS);
        if silence > 0 {
            let refilled = u64::from(self.level(now).0.saturating_sub(self.level(last).0)) * DROP_INTERVAL_TICKS;
            self.allowance = silence.saturating_sub(refilled);
        }
        self.last_read = Some(last.max(now));
    }

    /// C3b-fix-b (A-M1) — this client has packets waiting at this tick but is
    /// not catching up on a backlog (an ordinary tick's reading): whatever
    /// allowance is left is forfeit. The catch-up it was for is over.
    pub fn note_not_catching_up(&mut self) {
        self.allowance = 0;
    }

    /// C2b verify M4 — credit one `ClientInput` read during a catch-up: one
    /// client tick, `1 / DROP_INTERVAL_TICKS` of a token, counted in whole
    /// quarters, capacity [`DROP_BUCKET_CAPACITY`] as ever (a full bucket keeps
    /// no spare quarters). The server-time refill is unchanged and still
    /// counts; a client that sends only Drops sends no inputs and gets none of
    /// this.
    ///
    /// D-M1 — only an input whose tick (`input_tick`) advances past the last
    /// credited one earns it, and only while the client's silent ticks
    /// ([`Self::note_inbound`]) leave allowance: each credit spends one.
    pub fn credit_client_input(&mut self, now: u64, input_tick: u64) {
        let (tokens, since) = self.level(now);
        self.since = since;
        self.tokens = tokens;
        if input_tick <= self.last_credited || self.allowance == 0 {
            return;
        }
        self.last_credited = input_tick;
        self.allowance -= 1;
        if tokens >= DROP_BUCKET_CAPACITY {
            self.quarters = 0;
            return;
        }
        self.quarters += 1;
        if u64::from(self.quarters) >= DROP_INTERVAL_TICKS {
            self.quarters = 0;
            self.tokens += 1;
        }
    }

    /// May a drop go at tick `now`?
    pub fn ready(&self, now: u64) -> bool {
        self.level(now).0 > 0
    }

    /// Spend a token at tick `now`; `false` (and nothing spent) when empty.
    pub fn take(&mut self, now: u64) -> bool {
        let (tokens, since) = self.level(now);
        self.since = since;
        self.tokens = tokens;
        if tokens == 0 {
            return false;
        }
        self.tokens -= 1;
        true
    }
}

// ─── The server's steps ─────────────────────────────────────────────────────

/// May this server player act at all: a joiner's body, in the world, alive.
pub(crate) fn can_act(sp: &ServerPlayer) -> bool {
    sp.server_simulated && sp.is_present_and_alive()
}

/// May this server player's drop or window op (C3a-2a) be mirrored: a
/// joiner's body in the world, DEAD OR ALIVE. The client acted before it heard of its death, and
/// the server has no reason to refuse what the shadow should have followed
/// (C2b verify L4: a Craft was refused `NotNow` while a Drop from the same
/// body spawned).
pub(crate) fn can_mirror(sp: &ServerPlayer) -> bool {
    sp.server_simulated && sp.is_in_world()
}

/// The server's `Eat` for joiner `sp`, claiming `held`: judged, and if
/// accepted the body is fed and healed ([`eat`], `fed`: it stands in a fed place on the
/// server's world) and the eating cooldown starts. The caller takes the food from the shadow inventory (`Ok`) and
/// answers the client either way.
pub fn serve_eat(sp: &mut ServerPlayer, held: Option<&Item>, fed: bool) -> Result<(), ItemNote> {
    let value = judge_eat(can_act(sp), held, &sp.combat, sp.eat_cooldown)?;
    let poison = held.map_or(0, Item::eat_poison_ticks);
    eat(&mut sp.combat, value, poison, fed);
    sp.eat_cooldown = EAT_COOLDOWN_TICKS;
    Ok(())
}

/// The server's `Sleep` for joiner `sp` in the bed at `bed`, on `world` at
/// `world_time` on night `tonight`: judged, and if accepted the spawn point
/// is the bed's (a later Respawn stands the body on it), the body is healed
/// to full, hunger left alone, and the night is marked slept. The night also
/// counts for the bed's region in the world's use record (living world Tier 2
/// S3), once per night per region.
pub fn serve_sleep(
    sp: &mut ServerPlayer,
    world: &mut World,
    world_time: u32,
    tonight: u32,
    bed: [i32; 3],
) -> Result<(), ItemNote> {
    judge_sleep(
        can_act(sp),
        world.get_block(bed[0], bed[1], bed[2]),
        bed_in_reach(sp.player.eye_pos(), bed),
        is_night(world, world_time),
        tonight,
        sp.slept_night,
    )?;
    sp.spawn_pos = bed_spawn(bed);
    let max = sp.combat.max_health;
    sp.combat.heal(max);
    sp.slept_night = Some(tonight);
    world.use_record.note_slept_at(tonight, bed[0], bed[2]);
    // Tier 3 S8g-2 (plan §3.2) — a night in bed is a body transition (the rope goes).
    sp.fence_body();
    Ok(())
}

/// A joiner's drop the server spawns ([`serve_drop`]).
#[derive(Clone, Debug, PartialEq)]
pub struct DropServed {
    /// One of the claimed item (a tool whole), full fidelity.
    pub stack: ItemStack,
    /// The server body's eye and look, where the throw starts
    /// (`entity::q_drop_launch`).
    pub eye: Vec3,
    pub forward: Vec3,
    /// The shadow held one to take (else a log-only mismatch).
    pub paid: bool,
}

/// The server's `Drop` for joiner `sp` of `held` from hotbar slot
/// `hotbar_slot`: one taken from the shadow by the owed rule (a shortfall is
/// log-only: the item still spawns, as a placement still lands, until C3),
/// thrown from the server body. `None` — nothing spawns — for a body not in
/// the world or a claim that names no item (or a Plan, which has no wire
/// form). A dead body still drops: the client took the item from its hand
/// before it heard of the death, and the item is not lost.
pub fn serve_drop(sp: &mut ServerPlayer, hotbar_slot: usize, held: Option<Item>) -> Option<DropServed> {
    if !can_mirror(sp) {
        return None;
    }
    let held = held.filter(|item| !matches!(item, Item::Plan(_)))?;
    let paid = crate::joiner_actions::take_owed(&mut sp.inventory, hotbar_slot, &held, 1) == 1;
    Some(DropServed {
        stack: ItemStack { item: held, count: 1 },
        eye: sp.player.eye_pos(),
        forward: crate::camera::forward_from(sp.yaw, sp.pitch),
        paid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::MaterialId;

    fn bread() -> Item {
        Item::Material(MaterialId::Bread)
    }

    fn hungry() -> PlayerCombat {
        let mut c = PlayerCombat::new();
        c.hunger = 10;
        c
    }

    #[test]
    fn a_hungry_living_body_may_eat_food() {
        let value = judge_eat(true, Some(&bread()), &hungry(), 0).unwrap();
        assert_eq!(Some(value), bread().food_value());
    }

    #[test]
    fn a_hurt_but_full_body_may_eat() {
        let mut c = PlayerCombat::new();
        c.health = 15.0;
        assert!(judge_eat(true, Some(&bread()), &c, 0).is_ok());
    }

    #[test]
    fn eating_is_refused_full_dead_too_soon_or_not_food() {
        assert_eq!(judge_eat(true, Some(&bread()), &PlayerCombat::new(), 0), Err(ItemNote::NotHungry));
        assert_eq!(judge_eat(false, Some(&bread()), &hungry(), 0), Err(ItemNote::NotNow));
        assert_eq!(
            judge_eat(true, Some(&bread()), &hungry(), EAT_JITTER_SLACK_TICKS + 1),
            Err(ItemNote::TooSoon)
        );
        assert_eq!(
            judge_eat(true, Some(&Item::Material(MaterialId::Stick)), &hungry(), 0),
            Err(ItemNote::NotFood)
        );
        assert_eq!(judge_eat(true, None, &hungry(), 0), Err(ItemNote::NotFood));
    }

    #[test]
    fn the_server_forgives_the_jitter_slack_of_the_cooldown() {
        let ok = |left| judge_eat(true, Some(&bread()), &hungry(), left).is_ok();
        assert!(ok(0));
        assert!(ok(EAT_JITTER_SLACK_TICKS), "at the slack: accepted");
        assert!(!ok(EAT_JITTER_SLACK_TICKS + 1), "one tick more: refused");
        assert!(!ok(EAT_COOLDOWN_TICKS));
    }

    #[test]
    fn a_too_soon_eat_shows_no_toast() {
        assert_eq!(ItemNote::TooSoon.toast(), None);
    }

    #[test]
    fn eating_heals_and_feeds_by_the_food_value() {
        let mut c = hungry();
        c.health = 10.0;
        eat(&mut c, 5.0, 0, false);
        assert_eq!(c.health, 15.0);
        assert_eq!(c.hunger, 15);
        assert!(!c.is_poisoned());
        eat(&mut c, 1.0, 40, false);
        assert!(c.is_poisoned());
    }

    #[test]
    fn notes_round_trip_and_unknown_codes_read_as_nothing() {
        for n in [
            ItemNote::None,
            ItemNote::NotHungry,
            ItemNote::NotFood,
            ItemNote::TooSoon,
            ItemNote::NotNow,
            ItemNote::NotNight,
            ItemNote::SleptTonight,
            ItemNote::BedTooFar,
            ItemNote::NotABed,
            ItemNote::OutOfReach,
            ItemNote::NotHere,
            ItemNote::NotThatBlock,
            ItemNote::NothingToTake,
            ItemNote::RackFull,
            ItemNote::NotReady,
            ItemNote::HiveEmpty,
            ItemNote::HiveNeedsTool,
            ItemNote::FireFull,
            ItemNote::InventoryFull,
            ItemNote::NoAmmo,
            ItemNote::CartHere,
            ItemNote::NoWater,
            ItemNote::NothingBit,
            ItemNote::NoLine,
            ItemNote::NeedsFuel,
            ItemNote::FrictionNeedsFuel,
            ItemNote::NotDryEnough,
            ItemNote::FaceCovered,
            ItemNote::NotAFloor,
            ItemNote::NeedsGuests,
            ItemNote::NothingToShare,
            ItemNote::NeedsFood,
            ItemNote::FeastedToday,
            ItemNote::NoSuchGuest,
            ItemNote::LookAgain,
            ItemNote::NotYet,
            ItemNote::NotAgain,
            ItemNote::AlreadyThanked,
            ItemNote::NoRibbonHere,
            ItemNote::NoRoomToRecord,
            ItemNote::SignInToHelp,
            ItemNote::NotRaising,
            ItemNote::NeedsMaterials,
            ItemNote::TooManyBuilds,
            ItemNote::SignInToBuild,
            ItemNote::NoRoomForBuilder,
            ItemNote::SomeoneElseSets,
            ItemNote::ClearSocket,
            ItemNote::DrawingStays,
            ItemNote::NotYourDrawing,
            ItemNote::InAMoment,
        ] {
            assert_eq!(ItemNote::from_wire(n.to_wire()), n);
        }
        // Living world S1 — the Feast's two new refusals follow NothingToShare (30).
        // An older client reads them as nothing (a silent refusal), so no bump.
        assert_eq!((ItemNote::NeedsFood.to_wire(), ItemNote::FeastedToday.to_wire()), (31, 32));
        // Tier 3 S2 (v103) — the Welcome's one refusal follows FeastedToday; it has no toast (the Hearth window shows it).
        assert_eq!(ItemNote::NoSuchGuest.to_wire(), 33);
        assert_eq!(ItemNote::NoSuchGuest.toast(), None);
        // Tier 3 S9-9 (v113) — LookAgain keeps S6b-1's 34 (the merge is one line); the Works notes follow from 35.
        assert_eq!((ItemNote::LookAgain.to_wire(), ItemNote::NotYet.to_wire(), ItemNote::NotRaising.to_wire()), (34, 35, 41));
        assert_eq!(ItemNote::LookAgain.toast(), None, "shown in the window");
        // Tier 3 S6b-2 (v114) — the joined auto-build's four refusals follow NotRaising.
        assert_eq!(
            (ItemNote::NeedsMaterials.to_wire(), ItemNote::TooManyBuilds.to_wire(), ItemNote::SignInToBuild.to_wire(), ItemNote::NoRoomForBuilder.to_wire()),
            (42, 43, 44, 45)
        );
        // v121 — the Keystone refusals follow NoRoomForBuilder.
        assert_eq!((ItemNote::SomeoneElseSets.to_wire(), ItemNote::ClearSocket.to_wire()), (46, 47));
        assert_eq!((ItemNote::DrawingStays.to_wire(), ItemNote::NotYourDrawing.to_wire(), ItemNote::InAMoment.to_wire()), (48, 49, 50));
        assert_eq!(ItemNote::from_wire(51), ItemNote::None);
        // C3c-2 (v81) — the use-request codes follow InventoryFull, in order.
        assert_eq!(ItemNote::NoAmmo.to_wire(), 19);
        assert_eq!(ItemNote::NotDryEnough.to_wire(), 26);
        // C3c-3b (v84) — the attach codes follow NotDryEnough.
        assert_eq!((ItemNote::FaceCovered.to_wire(), ItemNote::NotAFloor.to_wire()), (27, 28));
        assert_eq!(ItemNote::NotAFloor.toast(), Some("Blank paper only lies flat on a floor."));
        assert_eq!(ItemNote::NoAmmo.toast(), None, "silent, as single-player's bow with no arrow is");
        assert_eq!(ItemNote::NothingBit.toast(), Some("You reeled in early — nothing bit."));
        assert_eq!(ItemNote::NotDryEnough.toast(), Some("The stick wasn't dry enough."));
        // C3b-2 — the block-use codes are appended after NotABed (8), in order.
        assert_eq!(ItemNote::OutOfReach.to_wire(), 9);
        assert_eq!(ItemNote::InventoryFull.to_wire(), 18);
        assert_eq!(ItemNote::NothingToTake.toast(), None, "silent, as single-player's click is");
        assert_eq!(ItemNote::RackFull.toast(), Some("Rack full"));
        assert_eq!(ItemNote::from_wire(200), ItemNote::None);
        assert_eq!(ItemNote::NotHungry.toast(), Some("You're not hungry."));
        assert_eq!(ItemNote::NotNight.toast(), Some("You can only sleep at night."));
        assert_eq!(ItemNote::SleptTonight.toast(), Some("You've already slept tonight."));
        assert_eq!(ItemNote::BedTooFar.toast(), Some("That bed is too far away."));
        assert_eq!(ItemNote::NotNow.toast(), None);
    }

    #[test]
    fn night_is_the_clients_brightness_rule_with_the_time_lock() {
        let mut w = World::new();
        assert!(is_night(&w, 0), "midnight");
        assert!(!is_night(&w, 12000), "noon");
        assert!(is_night(&w, 6000), "first light is still night");
        // The exact rule the client's bed has always used.
        for t in (0..24000).step_by(250) {
            assert_eq!(is_night(&w, t), crate::camera::compute_sun(t).1 < 0.3, "t={t}");
        }
        w.time_lock = "day".to_string();
        assert!(!is_night(&w, 0), "a day-locked world never sleeps");
        w.time_lock = "night".to_string();
        assert!(is_night(&w, 12000), "a night-locked world always may");
    }

    #[test]
    fn the_calendar_counts_a_night_at_each_dusk() {
        // `compute_sun`: 0 is midnight, 12000 noon; night is roughly
        // 17300..24000 and 0..6700.
        let mut cal = NightCalendar::default();
        cal.observe(12000);
        assert_eq!(cal.tonight(), 0);
        // Into the evening: a new night, the same one past midnight.
        cal.observe(20000);
        assert_eq!(cal.tonight(), 1);
        cal.observe(500);
        assert_eq!(cal.tonight(), 1, "past midnight is still the same night");
        // The host sleeps: the clock jumps to morning. The next dusk is the
        // next night.
        cal.observe(7000);
        assert_eq!(cal.tonight(), 1);
        cal.observe(19000);
        assert_eq!(cal.tonight(), 2);
        // A server started at night: that night is night 0.
        let mut at_night = NightCalendar::default();
        at_night.observe(0);
        assert_eq!(at_night.tonight(), 0);
    }

    #[test]
    fn sleeping_needs_a_bed_in_reach_at_night_once() {
        assert_eq!(judge_sleep(true, block::BED, true, true, 3, None), Ok(()));
        assert_eq!(judge_sleep(true, block::BED, true, true, 3, Some(2)), Ok(()));
        assert_eq!(judge_sleep(true, block::BED, true, true, 3, Some(3)), Err(ItemNote::SleptTonight));
        assert_eq!(judge_sleep(true, block::BED, true, false, 3, None), Err(ItemNote::NotNight));
        assert_eq!(judge_sleep(true, block::BED, false, true, 3, None), Err(ItemNote::BedTooFar));
        assert_eq!(judge_sleep(true, block::STONE, true, true, 3, None), Err(ItemNote::NotABed));
        assert_eq!(judge_sleep(false, block::BED, true, true, 3, None), Err(ItemNote::NotNow));
    }

    #[test]
    fn a_bed_is_in_reach_at_block_reach_and_not_beyond() {
        let eye = Vec3::new(0.5, 65.62, 0.5);
        assert!(bed_in_reach(eye, [2, 64, 0]));
        assert!(!bed_in_reach(eye, [12, 64, 0]));
    }

    #[test]
    fn the_bed_spawn_stands_on_top_of_the_bed() {
        assert_eq!(bed_spawn([3, 64, -2]), Vec3::new(3.5, 65.0, -1.5));
    }

    fn stick() -> Item {
        Item::Material(MaterialId::Stick)
    }

    // ─── C2b: dropping ───────────────────────────────────────────────────

    #[test]
    fn the_drop_bucket_holds_two_and_refills_one_per_interval() {
        assert_eq!((DROP_INTERVAL_TICKS, DROP_BUCKET_CAPACITY), (4, 2));
        let mut b = DropBucket::default();
        assert!(b.take(1000) && b.take(1000), "two at once");
        assert!(!b.ready(1000) && !b.take(1000), "then empty");
        assert!(!b.ready(1003));
        assert!(b.ready(1004) && b.take(1004));
        assert!(!b.take(1007));
        assert!(b.take(1008));
        // Idle long enough, it is full again — never fuller.
        assert!(b.take(2000) && b.take(2000));
        assert!(!b.take(2000));
        // A partial refill keeps its remainder: one token at +4, the next
        // at +8 from the same start, not from the later take.
        let mut b = DropBucket::default();
        b.take(0);
        b.take(0);
        assert!(b.take(6), "one back at +4");
        assert!(b.take(8), "and the next at +8");
    }

    /// A bucket whose client was silent for `silent` ticks before a backlog.
    fn after_silence(silent: u64) -> DropBucket {
        let mut b = DropBucket::default();
        b.note_inbound(0);
        b.note_inbound(silent + 1);
        b
    }

    /// C2b verify M4 — client-time credit: four inputs in a catch-up are one
    /// token, capacity holds, and nothing but inputs earns it.
    #[test]
    fn client_inputs_credit_the_bucket_a_quarter_token_each() {
        let mut b = after_silence(100);
        assert!(b.take(0) && b.take(0));
        assert!(!b.ready(0), "empty");
        for t in 1..=3 {
            b.credit_client_input(0, t);
        }
        assert!(!b.ready(0), "three quarters is not a token");
        b.credit_client_input(0, 4);
        assert!(b.take(0), "four inputs, one token");
        assert!(!b.take(0));
        // Capacity holds, and a full bucket keeps no spare quarters.
        let mut full = after_silence(1000);
        for t in 1..=100 {
            full.credit_client_input(0, t);
        }
        assert!(full.take(0) && full.take(0) && !full.take(0), "still capacity 2");
        for t in 101..=103 {
            full.credit_client_input(0, t);
        }
        assert!(!full.ready(0), "no hoarded quarters from the time it was full");
        // Server time still refills beside it.
        assert!(full.ready(DROP_INTERVAL_TICKS));
    }

    /// D-M1 — only an input whose tick advances past the last credited one
    /// earns credit: a replayed or stale input earns nothing.
    #[test]
    fn a_replayed_input_earns_no_client_time_credit() {
        let mut b = after_silence(1000);
        b.take(0);
        b.take(0);
        for _ in 0..100 {
            b.credit_client_input(0, 7);
        }
        assert!(!b.ready(0), "one quarter at most, however often tick 7 is replayed");
        b.credit_client_input(0, 5);
        assert!(!b.ready(0), "a tick behind the last credited earns nothing either");
        assert_eq!((b.quarters, b.last_credited), (1, 7));
    }

    /// D-M1 — the credit is capped at the ticks the client was silent: eight
    /// silent ticks are two tokens, however many fresh inputs follow; and a
    /// client that never goes silent earns nothing.
    #[test]
    fn the_credit_is_capped_at_the_ticks_the_client_was_silent() {
        let mut b = after_silence(8);
        b.take(0);
        b.take(0);
        for t in 1..=500 {
            b.credit_client_input(0, t);
        }
        assert!(b.take(0) && b.take(0) && !b.take(0), "eight quarters, two tokens");
        // Never silent: an input read every server tick, a standing backlog
        // of fresh ticks credited each time. Over 100 server ticks it earns
        // exactly what server time earns: one token per interval.
        let mut b = DropBucket::default();
        let mut taken = 0u32;
        let mut client_tick = 0;
        for now in 1..=100u64 {
            b.note_inbound(now);
            for _ in 0..16 {
                client_tick += 1;
                b.credit_client_input(now, client_tick);
            }
            while b.take(now) {
                taken += 1;
            }
        }
        assert!(taken <= 2 + 100 / DROP_INTERVAL_TICKS as u32, "honest rate only: {taken}");
    }

    /// A-M1 — silence is not banked. A client silent every other tick for an
    /// hour holds one tick of credit, not 36,000: when it then keeps a
    /// standing backlog of fresh inputs, it earns no more than the honest
    /// rate (a token per interval, the capacity to start).
    #[test]
    fn an_hour_of_every_other_tick_silence_banks_nothing() {
        let mut b = DropBucket::default();
        let mut client_tick = 0;
        for now in (2..=72_000u64).step_by(2) {
            // One packet a tick it is heard: not a catch-up, so no credit is
            // asked for, but each silence is noted.
            b.note_inbound(now);
            client_tick += 1;
        }
        let start = 72_000u64;
        let mut taken = 0u32;
        for now in start + 1..=start + 100 {
            b.note_inbound(now);
            for _ in 0..16 {
                client_tick += 1;
                b.credit_client_input(now, client_tick);
            }
            while b.take(now) {
                taken += 1;
            }
        }
        assert!(taken <= 2 + 100 / DROP_INTERVAL_TICKS as u32, "honest rate only, not a banked hour: {taken}");
    }

    /// A-M1 — the ticks server time already refilled during a silence are not
    /// credited a second time: eight silent ticks refilled two tokens by the
    /// clock, so the catch-up that follows adds nothing to them.
    #[test]
    fn the_clocks_refill_during_the_silence_is_not_credited_again() {
        let mut b = DropBucket::default();
        b.note_inbound(0);
        b.take(0);
        b.take(0);
        b.note_inbound(9);
        assert!(b.take(9) && b.take(9), "the clock refilled both");
        for t in 1..=100 {
            b.credit_client_input(9, t);
        }
        assert!(!b.ready(9), "and the catch-up adds none");
    }

    /// A-M1 — a tick with packets waiting that is not a catch-up forfeits
    /// what is left of the allowance; a catch-up that goes on over several
    /// ticks keeps it between them.
    #[test]
    fn an_allowance_survives_a_catch_up_and_not_the_end_of_one() {
        let mut b = after_silence(40);
        b.take(0);
        b.take(0);
        b.credit_client_input(0, 1);
        b.note_inbound(0); // the next tick of the same backlog: no new silence
        for t in 2..=8 {
            b.credit_client_input(0, t);
        }
        assert!(b.take(0), "eight quarters across two ticks: two tokens");
        let mut b = after_silence(40);
        b.take(0);
        b.take(0);
        b.note_not_catching_up();
        for t in 1..=100 {
            b.credit_client_input(0, t);
        }
        assert!(!b.ready(0), "forfeit when the catch-up is over");
    }

    /// A-M1 — a long silence is credited for at most
    /// [`MAX_CREDITED_SILENCE_TICKS`], less what the clock refilled.
    #[test]
    fn a_long_silence_is_credited_for_three_seconds_at_most() {
        let mut b = DropBucket::default();
        b.note_inbound(0);
        b.take(0);
        b.take(0);
        b.note_inbound(1001);
        // The clock has refilled both tokens; spend them, then catch up.
        let mut taken = 0u32;
        while b.take(1001) {
            taken += 1;
        }
        assert_eq!(taken, 2);
        for t in 1..=500 {
            b.credit_client_input(1001, t);
            while b.take(1001) {
                taken += 1;
            }
        }
        let credit_tokens = (MAX_CREDITED_SILENCE_TICKS / DROP_INTERVAL_TICKS) as u32;
        assert!(taken - 2 <= credit_tokens, "{} tokens of credit for a 1000-tick silence", taken - 2);
        assert!(taken - 2 > 0, "but a real stall is still credited");
    }

    #[test]
    fn a_drop_is_thrown_from_the_body_and_paid_from_the_shadow_if_it_can_be() {
        let mut sp = ServerPlayer::new(Vec3::new(3.5, 70.0, 3.5));
        sp.server_simulated = true;
        sp.connected = true;
        sp.awaiting_join = false;
        sp.inventory.set_slot(2, Some(ItemStack::new_material(MaterialId::Stick, 3)));
        let served = serve_drop(&mut sp, 2, Some(stick())).unwrap();
        assert!(served.paid);
        assert_eq!(served.stack, ItemStack::new_material(MaterialId::Stick, 1));
        assert_eq!(served.eye, sp.player.eye_pos());
        assert_eq!(sp.inventory.slot(2).unwrap().count, 2);
        // What the shadow lacks still drops, unpaid.
        let bone = Item::Material(MaterialId::Bone);
        assert!(!serve_drop(&mut sp, 0, Some(bone)).unwrap().paid);
        // A dead body still drops; one not in the world, an empty claim or
        // a Plan doesn't.
        sp.combat.dead = true;
        assert!(serve_drop(&mut sp, 2, Some(stick())).is_some());
        assert!(serve_drop(&mut sp, 2, None).is_none());
        sp.awaiting_join = true;
        assert!(serve_drop(&mut sp, 2, Some(stick())).is_none());
    }
}
