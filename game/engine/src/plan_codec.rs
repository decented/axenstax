//! Tier 3 S11 (T1, T2) — the hand-written serde of `PlanData` and `ArchitectPlaqueData`, so each can carry a
//! mark key without changing a byte of what was written before.
//!
//! bincode is positional: a field appended to a nested type moves every later byte of every bag, chest, grave,
//! window sync, `plan_store` file and `world.dat` that holds one, and the save reader re-encodes what it read
//! and compares it with the file. So:
//!
//! - **`PlanData`** encodes its thirteen fields as before and then, only when `version >= MARKED_PLAN_VERSION`,
//!   `mark: Option<MarkKey>`. The decoder reads the version first and reads `mark` only from that version, so
//!   every old byte stream decodes with `mark: None` and re-encodes byte for byte. `marker` is never encoded.
//! - **`ArchitectPlaqueData`** has no version byte. Its last field used to be `builder_credit:
//!   Option<BuilderCredit>`, whose tag byte is 0 or 1. The tag now also says whether a mark follows: 0 none,
//!   1 a credit, 2 a mark, 3 a credit then a mark. A row with no mark is byte for byte the old row.
//!
//! - **Block state** (`CapturedCell::meta`): a cell's binary form is its four old fields, byte for byte. A Plan
//!   of version `META_PLAN_VERSION` (3) or later encodes, after `mark`, `cell_meta: Vec<u8>`, one byte per cell
//!   in cell order (its length must equal the cells'), and the decoder reads it only from that version. A Plan
//!   is lifted to version 3 only when a cell has a state (`PlanData::lift_for_state`), so every Plan without
//!   one encodes, marks and hashes as before. Encoding a cell's state in a Plan of an older version is an
//!   error, never a silent drop.
//!
//! A human-readable format (the bundled `.plan.json` files) goes through a by-name form with the old
//! `#[serde(default)]`s; `mark` is written there only when present, and a cell's `meta` only when not 0.

use crate::builder::BuilderCredit;
use crate::plan::{
    default_authored_in, default_develop_state, default_plan_kind, ArchitectPlaqueData, CapturedCell,
    DerivationLink, DevelopState, PlanData, PlanKind, PlanLicense, MARKED_PLAN_VERSION, META_PLAN_VERSION,
};
use crate::plan_mark::MarkKey;
use serde::de::{Error as _, SeqAccess, Visitor};
use serde::ser::{Error as _, SerializeStruct, SerializeTuple};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const PLAN_FIELDS: &[&str] = &[
    "version",
    "name",
    "author_npub",
    "license",
    "derivation_chain",
    "is_master",
    "width",
    "depth",
    "height",
    "cells",
    "authored_in",
    "develop_state",
    "kind",
    "mark",
    "cell_meta",
];

/// The fields every version encodes (all but `mark`).
const PLAN_V1_FIELDS: usize = 13;

impl Serialize for PlanData {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let marked = self.version >= MARKED_PLAN_VERSION;
        debug_assert!(marked || self.mark.is_none(), "a version-1 Plan carries no mark (use PlanData::set_mark)");
        if self.version < META_PLAN_VERSION && self.has_state() {
            return Err(S::Error::custom("a Plan before version 3 carries no block state (use PlanData::lift_for_state)"));
        }
        let human = s.is_human_readable();
        let with_mark = if human { self.mark.is_some() } else { marked };
        let with_state = !human && self.version >= META_PLAN_VERSION;
        let mut st = s.serialize_struct("PlanData", PLAN_V1_FIELDS + usize::from(with_mark) + usize::from(with_state))?;
        st.serialize_field("version", &self.version)?;
        st.serialize_field("name", &self.name)?;
        st.serialize_field("author_npub", &self.author_npub)?;
        st.serialize_field("license", &self.license)?;
        st.serialize_field("derivation_chain", &self.derivation_chain)?;
        st.serialize_field("is_master", &self.is_master)?;
        st.serialize_field("width", &self.width)?;
        st.serialize_field("depth", &self.depth)?;
        st.serialize_field("height", &self.height)?;
        st.serialize_field("cells", &self.cells)?;
        st.serialize_field("authored_in", &self.authored_in)?;
        st.serialize_field("develop_state", &self.develop_state)?;
        st.serialize_field("kind", &self.kind)?;
        if with_mark {
            st.serialize_field("mark", &self.mark)?;
        } else {
            st.skip_field("mark")?;
        }
        if with_state {
            let states: Vec<u8> = self.cells.iter().map(|c| c.meta).collect();
            st.serialize_field("cell_meta", &states)?;
        } else {
            st.skip_field("cell_meta")?;
        }
        st.end()
    }
}

/// A cell's fields by name (human-readable formats only): `meta` only when not 0.
#[derive(Deserialize)]
struct CellByName {
    rx: u8,
    ry: u8,
    rz: u8,
    block_id: crate::block::BlockId,
    #[serde(default)]
    meta: u8,
}

impl Serialize for CapturedCell {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let named_state = s.is_human_readable() && self.meta != 0;
        let mut st = s.serialize_struct("CapturedCell", 4 + usize::from(named_state))?;
        st.serialize_field("rx", &self.rx)?;
        st.serialize_field("ry", &self.ry)?;
        st.serialize_field("rz", &self.rz)?;
        st.serialize_field("block_id", &self.block_id)?;
        // The binary form never carries the state here: a Plan carries it after its other fields.
        if named_state {
            st.serialize_field("meta", &self.meta)?;
        } else {
            st.skip_field("meta")?;
        }
        st.end()
    }
}

impl<'de> Deserialize<'de> for CapturedCell {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if d.is_human_readable() {
            let c = CellByName::deserialize(d)?;
            return Ok(CapturedCell { rx: c.rx, ry: c.ry, rz: c.rz, block_id: c.block_id, meta: c.meta });
        }
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = CapturedCell;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a Plan cell")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<CapturedCell, A::Error> {
                Ok(CapturedCell {
                    rx: required(&mut seq, 0)?,
                    ry: required(&mut seq, 1)?,
                    rz: required(&mut seq, 2)?,
                    block_id: required(&mut seq, 3)?,
                    meta: 0,
                })
            }
        }
        d.deserialize_struct("CapturedCell", &["rx", "ry", "rz", "block_id"], V)
    }
}

/// The by-name form (human-readable formats only).
#[derive(Deserialize)]
struct PlanByName {
    version: u8,
    name: String,
    author_npub: String,
    license: PlanLicense,
    derivation_chain: Vec<DerivationLink>,
    is_master: bool,
    width: u8,
    depth: u8,
    height: u8,
    cells: Vec<CapturedCell>,
    #[serde(default = "default_authored_in")]
    authored_in: String,
    #[serde(default = "default_develop_state")]
    develop_state: DevelopState,
    #[serde(default = "default_plan_kind")]
    kind: PlanKind,
    #[serde(default)]
    mark: Option<MarkKey>,
}

impl<'de> Deserialize<'de> for PlanData {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if d.is_human_readable() {
            let p = PlanByName::deserialize(d)?;
            if p.mark.is_some() && p.version < MARKED_PLAN_VERSION {
                return Err(D::Error::custom("a version-1 Plan carries no mark"));
            }
            if p.version < META_PLAN_VERSION && p.cells.iter().any(|c| c.meta != 0) {
                return Err(D::Error::custom("a Plan before version 3 carries no block state"));
            }
            return Ok(PlanData {
                version: p.version,
                name: p.name,
                author_npub: p.author_npub,
                license: p.license,
                derivation_chain: p.derivation_chain,
                is_master: p.is_master,
                width: p.width,
                depth: p.depth,
                height: p.height,
                cells: p.cells,
                authored_in: p.authored_in,
                develop_state: p.develop_state,
                kind: p.kind,
                mark: p.mark,
                marker: None,
            });
        }
        d.deserialize_struct("PlanData", PLAN_FIELDS, PlanVisitor)
    }
}

struct PlanVisitor;

fn required<'de, T: Deserialize<'de>, A: SeqAccess<'de>>(seq: &mut A, i: usize) -> Result<T, A::Error> {
    seq.next_element()?.ok_or_else(|| A::Error::invalid_length(i, &"a Plan's fields"))
}

impl<'de> Visitor<'de> for PlanVisitor {
    type Value = PlanData;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a Plan")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<PlanData, A::Error> {
        let version: u8 = required(&mut seq, 0)?;
        let name = required(&mut seq, 1)?;
        let author_npub = required(&mut seq, 2)?;
        let license = required(&mut seq, 3)?;
        let derivation_chain = required(&mut seq, 4)?;
        let is_master = required(&mut seq, 5)?;
        let width = required(&mut seq, 6)?;
        let depth = required(&mut seq, 7)?;
        let height = required(&mut seq, 8)?;
        let cells = required(&mut seq, 9)?;
        let authored_in = seq.next_element()?.unwrap_or_else(default_authored_in);
        let develop_state = seq.next_element()?.unwrap_or_else(default_develop_state);
        let kind = seq.next_element()?.unwrap_or_else(default_plan_kind);
        // The version-aware tail: only a Plan of the marked version has the field at all.
        let mark = if version >= MARKED_PLAN_VERSION { required(&mut seq, 13)? } else { None };
        let mut cells: Vec<CapturedCell> = cells;
        // Block state: one byte per cell, only from version 3, and exactly as many as there are cells.
        if version >= META_PLAN_VERSION {
            let states: Vec<u8> = required(&mut seq, 14)?;
            if states.len() != cells.len() {
                return Err(A::Error::invalid_length(states.len(), &"one block state per cell"));
            }
            for (c, m) in cells.iter_mut().zip(states) {
                c.meta = m;
            }
        }
        Ok(PlanData {
            version,
            name,
            author_npub,
            license,
            derivation_chain,
            is_master,
            width,
            depth,
            height,
            cells,
            authored_in,
            develop_state,
            kind,
            mark,
            marker: None,
        })
    }
}

/// The plaque row's shared tag: bit 0 a credit follows, bit 1 a mark follows.
struct PlaqueTail<'a> {
    credit: &'a Option<BuilderCredit>,
    mark: &'a Option<MarkKey>,
}

impl Serialize for PlaqueTail<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let tag = u8::from(self.credit.is_some()) | (u8::from(self.mark.is_some()) << 1);
        let mut t = s.serialize_tuple(1 + usize::from(self.credit.is_some()) + usize::from(self.mark.is_some()))?;
        t.serialize_element(&tag)?;
        if let Some(c) = self.credit {
            t.serialize_element(c)?;
        }
        if let Some(m) = self.mark {
            t.serialize_element(m)?;
        }
        t.end()
    }
}

struct PlaqueTailOwned {
    credit: Option<BuilderCredit>,
    mark: Option<MarkKey>,
}

impl<'de> Deserialize<'de> for PlaqueTailOwned {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = PlaqueTailOwned;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a plaque's credit and mark")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<PlaqueTailOwned, A::Error> {
                let tag: u8 = required(&mut seq, 0)?;
                if tag > 3 {
                    return Err(A::Error::custom(format!("plaque tag {tag} is not 0 to 3")));
                }
                let credit = if tag & 1 == 1 { Some(required(&mut seq, 1)?) } else { None };
                let mark = if tag & 2 == 2 { Some(required(&mut seq, 2)?) } else { None };
                Ok(PlaqueTailOwned { credit, mark })
            }
        }
        d.deserialize_tuple(3, V)
    }
}

/// The by-name plaque form (human-readable formats only).
#[derive(Deserialize)]
struct PlaqueByName {
    chain: Vec<DerivationLink>,
    #[serde(default = "default_authored_in")]
    authored_in: String,
    #[serde(default)]
    builder_credit: Option<BuilderCredit>,
    #[serde(default)]
    mark: Option<MarkKey>,
}

impl Serialize for ArchitectPlaqueData {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if s.is_human_readable() {
            let mut st = s.serialize_struct("ArchitectPlaqueData", 3 + usize::from(self.mark.is_some()))?;
            st.serialize_field("chain", &self.chain)?;
            st.serialize_field("authored_in", &self.authored_in)?;
            st.serialize_field("builder_credit", &self.builder_credit)?;
            if self.mark.is_some() {
                st.serialize_field("mark", &self.mark)?;
            } else {
                st.skip_field("mark")?;
            }
            return st.end();
        }
        let mut st = s.serialize_struct("ArchitectPlaqueData", 3)?;
        st.serialize_field("chain", &self.chain)?;
        st.serialize_field("authored_in", &self.authored_in)?;
        st.serialize_field("builder_credit", &PlaqueTail { credit: &self.builder_credit, mark: &self.mark })?;
        st.end()
    }
}

impl<'de> Deserialize<'de> for ArchitectPlaqueData {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if d.is_human_readable() {
            let p = PlaqueByName::deserialize(d)?;
            return Ok(ArchitectPlaqueData {
                chain: p.chain,
                authored_in: p.authored_in,
                builder_credit: p.builder_credit,
                mark: p.mark,
            });
        }
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = ArchitectPlaqueData;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a plaque row")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<ArchitectPlaqueData, A::Error> {
                let chain = required(&mut seq, 0)?;
                let authored_in = seq.next_element()?.unwrap_or_else(default_authored_in);
                let tail: Option<PlaqueTailOwned> = seq.next_element()?;
                let (builder_credit, mark) = tail.map(|t| (t.credit, t.mark)).unwrap_or((None, None));
                Ok(ArchitectPlaqueData { chain, authored_in, builder_credit, mark })
            }
        }
        d.deserialize_struct("ArchitectPlaqueData", &["chain", "authored_in", "builder_credit"], V)
    }
}

#[cfg(test)]
mod tests;
