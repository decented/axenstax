//! The saved Place table: `WorldSave` field 64's layout (T §11.2), exactly as
//! the spec lays it out (field order and types are the bincode encoding), and
//! the conversions to and from the in-memory table. An invalid row is a warned
//! drop, never a refusal and never a panic.

use serde::{Deserialize, Serialize};

use crate::authorship::AuthorKey;

use super::land::{Land, ASK_IN_BUILD};
use super::scan::{TAU_DOWN, TAU_UP};
use super::standing::Seen;
use super::state::{
    Column, Machine, Member, Pending, Place, PlaceKey, PlaceKind, Places, RungState, ShelfDay,
    ECO_MAX, ECO_UNSCANNED, FOOTPRINT_COLUMNS, FULL, MAX_PLACES,
};

/// Longest `last_name`, in bytes.
pub const NAME_MAX: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPlaces {
    pub pace: u8,
    pub lived_ticks: u64,
    pub next_incarnation: u32,
    pub scan_after: Option<(i32, i32)>,
    pub places: Vec<SavedPlace>,
    pub machines: Vec<SavedMachine>,
    pub crews: Vec<(i32, i32, i32)>,
    pub shelf_days: Vec<SavedShelfDay>,
    pub lighters: Vec<SavedLighter>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedShelfDay {
    pub cell: (i32, i32, i32),
    pub day: u32,
    pub start_fill: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedLighter {
    pub cell: (i32, i32, i32),
    pub key: AuthorKey,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedMachine {
    pub cell: (i32, i32, i32),
    pub kind: u8,
    pub last_output_tick: Option<u64>,
    pub timer: u32,
    pub grove: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedRung {
    pub progress: u32,
    pub plentiful: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedColumn {
    pub eco: u8,
    pub aim: u8,
    pub crops: [u8; 10],
    pub marks: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedMember {
    pub key: AuthorKey,
    pub joined_seq: u32,
    pub joined_lived_day: u32,
    pub last_name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPending {
    pub key: AuthorKey,
    pub earned: u8,
    pub welcomed: bool,
    pub gave_day: u32,
    pub gave_net: i32,
    pub last_deed_lived_day: u32,
    pub last_name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPlace {
    pub key: (i32, i32),
    pub kind: u8,
    pub incarnation: u32,
    pub founder: Option<AuthorKey>,
    pub hearth: Option<(i32, i32, i32)>,
    pub removed_lived_day: u32,
    pub land: u8,
    pub life: u16,
    pub life_rem: i16,
    pub life_known: bool,
    pub was_alive: bool,
    pub cursor: u8,
    pub wrapped: bool,
    pub columns: Vec<SavedColumn>,
    pub rungs: [SavedRung; 5],
    pub capacity: [u16; 5],
    pub counted_tick: Option<u64>,
    pub asks: [u8; 3],
    pub day_marked: u32,
    pub eco_mark: u16,
    pub eco_mark_prev: u16,
    pub strain2: u8,
    pub ballast15: u8,
    pub members: Vec<SavedMember>,
    pub next_seq: u32,
    pub pending: Vec<SavedPending>,
}

impl Places {
    /// The saved form, every list sorted (the table's own order). The world's
    /// pace is the caller's to give: the table does not hold it.
    pub fn to_saved(&self, world_pace: u8) -> SavedPlaces {
        let pace = world_pace;
        SavedPlaces {
            pace,
            lived_ticks: self.lived_ticks,
            next_incarnation: self.next_incarnation,
            scan_after: self.scan_after.map(PlaceKey::to_tuple),
            places: self.places.values().map(save_place).collect(),
            machines: self
                .machines
                .iter()
                .map(|(&cell, m)| SavedMachine {
                    cell,
                    kind: m.kind,
                    last_output_tick: m.last_output_tick,
                    timer: m.timer,
                    grove: m.grove,
                })
                .collect(),
            crews: self.crews.iter().copied().collect(),
            shelf_days: self
                .shelf_days
                .iter()
                .map(|(&cell, d)| SavedShelfDay { cell, day: d.day, start_fill: d.start_fill })
                .collect(),
            lighters: self.lighters.iter().map(|(&cell, key)| SavedLighter { cell, key: key.clone() }).collect(),
        }
    }

    /// The table a saved form holds, and the pace it carried. Every invalid row
    /// is dropped with a warning. Rows are taken in key order (a stable sort of
    /// the saved list, which is sorted already), so the earlier key wins: the
    /// later of two rows with one key, a row whose footprint overlaps an
    /// accepted Place of any kind (a Removed one included), and any row past
    /// `MAX_PLACES` are dropped. Duplicate nested rows (members, pending,
    /// lighters, crews) are warned drops too.
    pub fn from_saved(saved: SavedPlaces) -> (Places, u8) {
        let mut out = Places {
            lived_ticks: saved.lived_ticks,
            next_incarnation: saved.next_incarnation.max(1),
            scan_after: saved.scan_after.map(PlaceKey::from_tuple),
            ..Places::default()
        };
        let mut rows = saved.places;
        rows.sort_by_key(|r| r.key);
        for row in rows {
            let key = PlaceKey::from_tuple(row.key);
            match restore_place(row) {
                Ok(_) if out.places.contains_key(&key) => {
                    log::warn!("places: dropped a second row for key {key:?}");
                }
                Ok(_) if out.places.len() >= MAX_PLACES => {
                    log::warn!("places: dropped the row for key {key:?}: the table holds {MAX_PLACES} Places");
                }
                Ok(_) if out.overlaps_any(key) => {
                    log::warn!("places: dropped the row for key {key:?}: its footprint overlaps another Place");
                }
                Ok(place) => {
                    out.places.insert(key, place);
                }
                Err(why) => log::warn!("places: dropped the row for key {key:?}: {why}"),
            }
        }
        for m in saved.machines {
            if m.kind > 3 || m.grove >= 128 || out.machines.contains_key(&m.cell) {
                log::warn!("places: dropped a machine row at {:?}", m.cell);
                continue;
            }
            out.machines.insert(
                m.cell,
                Machine { kind: m.kind, last_output_tick: m.last_output_tick, timer: m.timer, grove: m.grove },
            );
        }
        for cell in saved.crews {
            if !out.crews.insert(cell) {
                log::warn!("places: dropped a second crew row at {cell:?}");
            }
        }
        for d in saved.shelf_days {
            if d.start_fill > 127 || out.shelf_days.contains_key(&d.cell) {
                log::warn!("places: dropped a shelf baseline at {:?}", d.cell);
                continue;
            }
            out.shelf_days.insert(d.cell, ShelfDay { day: d.day, start_fill: d.start_fill });
        }
        for l in saved.lighters {
            if out.lighters.contains_key(&l.cell) {
                log::warn!("places: dropped a second lighter row at {:?}", l.cell);
                continue;
            }
            out.lighters.insert(l.cell, l.key);
        }
        (out, saved.pace)
    }
}

fn save_place(p: &Place) -> SavedPlace {
    SavedPlace {
        key: p.key.to_tuple(),
        kind: p.kind.code(),
        incarnation: p.incarnation,
        founder: p.founder.clone(),
        hearth: p.hearth,
        removed_lived_day: p.removed_lived_day,
        land: Land::code_of(p.land),
        life: p.life,
        life_rem: p.life_rem,
        life_known: p.life_known,
        was_alive: p.was_alive,
        cursor: p.cursor,
        wrapped: p.wrapped,
        columns: p
            .columns
            .iter()
            .map(|c| SavedColumn { eco: c.eco, aim: c.aim, crops: c.crops, marks: c.marks })
            .collect(),
        rungs: p.rungs.map(|r| SavedRung { progress: r.progress, plentiful: r.plentiful }),
        capacity: p.capacity,
        counted_tick: p.counted_tick,
        asks: p.asks,
        day_marked: p.day_marked,
        eco_mark: p.eco_mark,
        eco_mark_prev: p.eco_mark_prev,
        strain2: p.strain2,
        ballast15: p.ballast15,
        members: p
            .members
            .iter()
            .map(|(k, m)| SavedMember {
                key: k.clone(),
                joined_seq: m.joined_seq,
                joined_lived_day: m.joined_lived_day,
                last_name: m.last_name.clone(),
            })
            .collect(),
        next_seq: p.next_seq,
        pending: p
            .pending
            .iter()
            .map(|(k, q)| SavedPending {
                key: k.clone(),
                earned: q.earned,
                welcomed: q.welcomed,
                gave_day: q.gave_day,
                gave_net: q.gave_net,
                last_deed_lived_day: q.last_deed_lived_day,
                last_name: q.last_name.clone(),
            })
            .collect(),
    }
}

fn restore_place(row: SavedPlace) -> Result<Place, &'static str> {
    let kind = PlaceKind::from_code(row.kind).ok_or("no such kind")?;
    let land = Land::from_code(row.land).ok_or("no such land")?;
    if row.columns.len() != FOOTPRINT_COLUMNS {
        return Err("a footprint is exactly 81 columns");
    }
    if usize::from(row.cursor) >= FOOTPRINT_COLUMNS {
        return Err("cursor past column 80");
    }
    if row.life > 1_000 {
        return Err("life above 1,000");
    }
    // The ease leaves |rem| < tau: tau is 360 going up and 2,400 going down (T §3.4).
    if !(-(TAU_DOWN - 1)..=TAU_UP - 1).contains(&i32::from(row.life_rem)) {
        return Err("life remainder out of range");
    }
    if row.asks.iter().any(|&a| usize::from(a) >= ASK_IN_BUILD.len()) {
        return Err("an ask that is not in the list");
    }
    if row.eco_mark > 1_000 || row.eco_mark_prev > 1_000 {
        return Err("an ecological mark above 1,000");
    }
    if row.rungs.iter().any(|r| r.progress > FULL) {
        return Err("progress above 10^9");
    }
    if !(2..=6).contains(&row.strain2) || !(15..=75).contains(&row.ballast15) {
        return Err("strain or ballast out of range");
    }
    if row.members.iter().any(|m| m.last_name.len() > NAME_MAX)
        || row.pending.iter().any(|m| m.last_name.len() > NAME_MAX)
    {
        return Err("a name past 32 bytes");
    }
    let mut columns = [Column::UNSCANNED; FOOTPRINT_COLUMNS];
    for (slot, c) in columns.iter_mut().zip(&row.columns) {
        let eco_ok = c.eco == ECO_UNSCANNED || c.eco <= ECO_MAX;
        if !eco_ok || c.aim > ECO_MAX || c.marks > 3 || c.crops.iter().any(|&n| n > 16) {
            return Err("a column out of range");
        }
        *slot = Column { eco: c.eco, aim: c.aim, crops: c.crops, marks: c.marks };
    }
    let mut place = Place::new(PlaceKey::from_tuple(row.key), kind, row.incarnation);
    place.founder = row.founder;
    place.hearth = row.hearth;
    place.removed_lived_day = row.removed_lived_day;
    place.land = land;
    place.life = row.life;
    place.life_rem = row.life_rem;
    place.life_known = row.life_known;
    place.was_alive = row.was_alive;
    place.cursor = row.cursor;
    place.wrapped = row.wrapped;
    place.columns = columns;
    for (slot, r) in place.rungs.iter_mut().zip(&row.rungs) {
        *slot = RungState { progress: r.progress, plentiful: r.plentiful };
    }
    place.capacity = row.capacity;
    place.counted_tick = row.counted_tick;
    place.asks = row.asks;
    place.day_marked = row.day_marked;
    place.eco_mark = row.eco_mark;
    place.eco_mark_prev = row.eco_mark_prev;
    place.strain2 = row.strain2;
    place.ballast15 = row.ballast15;
    for m in row.members {
        if place.members.contains_key(&m.key) {
            log::warn!("places: dropped a second member row in {:?}", place.key);
            continue;
        }
        place.members.insert(
            m.key,
            Member { joined_seq: m.joined_seq, joined_lived_day: m.joined_lived_day, last_name: m.last_name },
        );
    }
    place.next_seq = row.next_seq;
    for q in row.pending {
        if place.pending.contains_key(&q.key) {
            log::warn!("places: dropped a second pending row in {:?}", place.key);
            continue;
        }
        place.pending.insert(
            q.key,
            Pending {
                earned: q.earned,
                welcomed: q.welcomed,
                gave_day: q.gave_day,
                gave_net: q.gave_net,
                last_deed_lived_day: q.last_deed_lived_day,
                last_name: q.last_name,
                // T §7.2: the seen sets are runtime only, empty after every load.
                seen: Seen::default(),
            },
        );
    }
    Ok(place)
}
