//! Tier 3 S9-8 — the Work Plaque, thanks, Ribbons and garlands, at local seats (plan §S9-8; Spec W §4.2, §4.3).
//! RED skeleton: the rules arrive in the GREEN commit.

use glam::Vec3;

use super::holder::{Holder, WorkRef};
use super::names::Route;
use super::state::{SavedWork, WorkKey};
use crate::places::state::Cell;
use crate::world::World;

pub const LIGHT_REACH: f32 = 8.0;
pub const NAMES_A_LINE: usize = 16;
pub const AND_OTHERS: &str = "and others";
pub const OLD_BUILDERS: &str = "A work of the old builders";
pub const RAISED_BY_THE_PEOPLE: &str = "Raised by the people of this place.";
pub const A_RIBBON: &str = "A ribbon.";
pub const GARLANDS_DRAWN: usize = 8;
pub const GARLANDS_HELD: usize = 255;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThanksLine {
    pub from: WorkKey,
    pub text: String,
    pub hung: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub rev: u32,
    pub to: Vec<(WorkKey, String)>,
    pub parts: Vec<(u8, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkBody {
    pub name: String,
    pub finished_day: Option<u32>,
    pub size_line: String,
    pub lines: Vec<String>,
    pub thanks: Vec<ThanksLine>,
    pub offer: Option<Offer>,
    pub garlands: usize,
    pub may_garland: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThanksRefusal {
    LookAgain,
    SignedIn,
    NotYours,
    Given,
    NotThankable,
    NoRoom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonRefusal {
    LookAgain,
    SignedIn,
    NotYours,
    Hung,
    NotHere,
    ForeignPlot,
    Commons,
    NoRoom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GarlandRefusal {
    LookAgain,
    SignedIn,
    OnTheList,
    Given,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RibbonArm {
    pub holder: Holder,
    pub from: WorkKey,
}

impl RibbonArm {
    pub fn holds(&self, _world: &World, _seat: usize, _visit: u64, _dead: bool, _opening_now: u64) -> bool {
        true
    }
}

#[derive(Clone, Debug, Default)]
pub struct Garlands;

impl Garlands {
    pub fn clear(&mut self) {}
    pub fn give(&mut self, _work: WorkRef, _key: WorkKey) -> bool {
        true
    }
    pub fn drawn(&self, _work: WorkRef) -> usize {
        0
    }
}

pub fn plaque_cell(_w: &SavedWork) -> Option<Cell> {
    None
}

pub fn at_plaque(_world: &World, _cell: Cell) -> Option<usize> {
    None
}

pub fn view_body(_world: &World, _at: usize, _viewer: Option<&WorkKey>, _route: Route) -> Option<WorkBody> {
    None
}

pub fn thank(
    _world: &mut World,
    _seat: usize,
    _holder: &Holder,
    _to: &WorkKey,
    _part: u8,
    _day: u32,
    _owner: impl FnOnce() -> Option<String>,
) -> Result<(), ThanksRefusal> {
    Ok(())
}

pub fn place_ribbon(_world: &mut World, _seat: usize, _arm: &RibbonArm, _cell: Cell, _creative: bool) -> Result<(), RibbonRefusal> {
    Ok(())
}

pub fn ribbon_text(_world: &World, _cell: Cell, _route: Route) -> String {
    String::new()
}

pub fn ribbon_gone(_world: &mut World, _cell: Cell) {}

pub fn reconcile(_world: &mut World) {}

pub fn give_garland(_world: &mut World, _seat: usize, _holder: &Holder) -> Result<(), GarlandRefusal> {
    Ok(())
}

pub fn lights(_world: &World, _seat: usize, _feet: Vec3) -> Vec<Cell> {
    Vec::new()
}
