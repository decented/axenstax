//! A race's start line and finish gate (Trials art review M3). In front of the
//! runner, across the course, a flush line of cream and charcoal blocks with a
//! red flag on a post at each end; at the finish the same line under a gate of
//! yellow paper lanterns, which stands out from far away.
//!
//! Laid only on a race's own arena (a fresh world on its pinned seed, see
//! [`super::on_pinned_course`]), so nobody's own ground is ever painted; a
//! practice run elsewhere keeps the plain three-lantern beacon. The marks are
//! dressing, not course: the line is painted into the top block of the ground,
//! which keeps its height, and the posts stand to the sides of the straight
//! line from start to finish, so laying them needs no new
//! [`super::RACE_COURSE`] (moving a start does).
//!
//! Pure: the caller reads the world through [`Land`], writes the cells and
//! re-meshes.

use crate::block::{self, BlockId};

/// Cells from the runner's start to the start line, along the course.
pub const LINE_AHEAD: i32 = 4;
/// The distances tried for the start line, in order: the first whose five
/// cells are level ground is used ([`LINE_AHEAD`] if none), so on rough
/// country the line does not break over a step.
pub const AHEAD_TRIES: [i32; 5] = [LINE_AHEAD, 3, 5, 6, 2];
/// Half the line's width: it is `2 * HALF + 1` = 5 blocks wide.
pub const HALF: i32 = 2;
/// The posts stand this far across from the line's middle.
pub const POST: i32 = 3;
/// A line cell whose ground is further than this above or below the line's
/// middle is not painted (a hillside or a hollow).
pub const REACH: i32 = 4;
/// The gate's lintel stands this far above the highest ground under it.
pub const GATE_HEIGHT: i32 = 4;

/// The runner's opening look, a little below level (radians, negative is
/// down): the start line and the first stretch are in view, not half sky.
pub const START_PITCH: f32 = -0.12;

/// The line's two colours, alternating across it.
pub const LINE: [BlockId; 2] = [block::LIMESTONE, block::COAL_BLOCK];

/// One block to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub at: [i32; 3],
    pub block: BlockId,
}

/// What the marks need to know about the world.
pub trait Land {
    fn block(&self, x: i32, y: i32, z: i32) -> BlockId;
    /// Natural ground a line can be painted into: solid and opaque, and not a
    /// tree (a trunk or leaves).
    fn is_ground(&self, b: BlockId) -> bool;
}

/// The course's unit steps on the grid, `(along, across)`: along the axis
/// nearer the finish (x on a tie), and across at right angles to it.
pub fn axes(start: [i32; 2], finish: [i32; 2]) -> ([i32; 2], [i32; 2]) {
    let (dx, dz) = (finish[0] - start[0], finish[1] - start[1]);
    if dx == 0 && dz == 0 {
        ([0, 1], [1, 0])
    } else if dx.abs() >= dz.abs() {
        ([dx.signum(), 0], [0, 1])
    } else {
        ([0, dz.signum()], [1, 0])
    }
}

/// The middle of a start line `ahead` cells along the course, and across by as
/// much as the straight line to the finish drifts sideways in that distance, so
/// the line is centred on the runner's way (a diagonal course crosses it in the
/// middle, never at a post).
pub fn line_centre(start: [i32; 2], finish: [i32; 2], ahead: i32) -> [i32; 2] {
    let (along, across) = axes(start, finish);
    let d = [finish[0] - start[0], finish[1] - start[1]];
    let run = (d[0] * along[0] + d[1] * along[1]).max(1);
    let drift = d[0] * across[0] + d[1] * across[1];
    let side = ((ahead * drift) as f32 / run as f32).round() as i32;
    [
        start[0] + along[0] * ahead + across[0] * side,
        start[1] + along[1] * ahead + across[1] * side,
    ]
}

/// The middle of the start line: the first of [`AHEAD_TRIES`] whose five cells
/// have ground at one height, else [`LINE_AHEAD`] ahead.
pub fn start_centre(land: &impl Land, start: [i32; 2], finish: [i32; 2], near: i32) -> [i32; 2] {
    let (_, across) = axes(start, finish);
    AHEAD_TRIES
        .iter()
        .map(|&ahead| line_centre(start, finish, ahead))
        .find(|c| {
            let g: Vec<Option<i32>> =
                (-HALF..=HALF).map(|k| ground_near(land, c[0] + across[0] * k, c[1] + across[1] * k, near)).collect();
            g[0].is_some() && g.iter().all(|y| *y == g[0])
        })
        .unwrap_or_else(|| line_centre(start, finish, LINE_AHEAD))
}

/// The ground at column `(x, z)` near `near` (the top of the runner's ground):
/// the highest ground block within [`REACH`], with no water over it. `None`
/// when the column's ground is out of reach or under water.
pub fn ground_near(land: &impl Land, x: i32, z: i32, near: i32) -> Option<i32> {
    if is_ground(land, land.block(x, near + REACH + 1, z)) {
        return None; // the ground rises past the reach here
    }
    for y in (near - REACH..=near + REACH).rev() {
        let b = land.block(x, y, z);
        if b == block::WATER || b == block::LAVA {
            return None;
        }
        if is_ground(land, b) {
            return Some(y);
        }
    }
    None
}

/// Something growing on the ground (grass, a flower) that a mark replaces.
fn is_plant(land: &impl Land, b: BlockId) -> bool {
    b != block::AIR && b != block::WATER && b != block::LAVA && !land.is_ground(b) && !is_mark(b)
}

/// The marks' own blocks above the ground, never taken for ground or plants, so
/// laying the marks again (Try again) finds the same ground and writes the same
/// cells. A paper lantern and a banner are solid opaque cubes, so a [`Land`]
/// would otherwise read the lintel or a flag as ground and stack a new gate or
/// flag on top of the old one on every retry.
fn is_mark(b: BlockId) -> bool {
    b == block::FENCE_POST || b == block::BANNER_RED || b == block::PAPER_LANTERN_YELLOW
}

/// Ground a mark can stand on or be painted into: the land's ground, never a mark.
fn is_ground(land: &impl Land, b: BlockId) -> bool {
    land.is_ground(b) && !is_mark(b)
}

/// The block a finish stands on in a column whose top is `top`, read down
/// through air, water and the finish's own lanterns (a gate's lintel, a
/// practice beacon), so a retry or a repeat `/trial` finds the ground the first
/// run found, not the top of its own beacon. `None` for an empty column.
pub fn finish_ground(top: i32, block_at: impl Fn(i32) -> BlockId) -> Option<i32> {
    (1..=top).rev().find(|&y| {
        let b = block_at(y);
        b != block::AIR && b != block::WATER && b != block::PAPER_LANTERN_YELLOW
    })
}

/// The plain finish beacon away from a race's own arena (practice): three
/// yellow lanterns on `surf`. Laid again on the ground [`finish_ground`]
/// finds, it writes the same three cells, so it never grows.
pub fn practice_beacon(x: i32, surf: i32, z: i32) -> [Mark; 3] {
    [1, 2, 3].map(|dy| Mark { at: [x, surf + dy, z], block: block::PAPER_LANTERN_YELLOW })
}

/// The painted line across the course through `centre`, `along` / `across` the
/// course, at ground near `near`: each cell's top ground block takes the line's
/// colour and whatever grows on it is cleared. Returns the marks and the ground
/// of each cell across (`-POST..=POST`, `None` where there is none in reach).
fn line(land: &impl Land, centre: [i32; 2], across: [i32; 2], near: i32, out: &mut Vec<Mark>) -> Vec<Option<i32>> {
    let mut grounds = Vec::new();
    for k in -POST..=POST {
        let (x, z) = (centre[0] + across[0] * k, centre[1] + across[1] * k);
        let g = ground_near(land, x, z, near);
        grounds.push(g);
        let Some(g) = g else { continue };
        if k.abs() > HALF {
            continue;
        }
        out.push(Mark { at: [x, g, z], block: LINE[(k + HALF) as usize % 2] });
        for dy in 1..=2 {
            if is_plant(land, land.block(x, g + dy, z)) {
                out.push(Mark { at: [x, g + dy, z], block: block::AIR });
            }
        }
    }
    grounds
}

/// The start line in front of a runner who starts at `start` (feet on `near + 1`)
/// and runs to `finish`: the painted line, and a fence post with a red flag at
/// each end.
pub fn start_line(land: &impl Land, start: [i32; 2], finish: [i32; 2], near: i32) -> Vec<Mark> {
    let (_, across) = axes(start, finish);
    let centre = start_centre(land, start, finish, near);
    let mut out = Vec::new();
    let grounds = line(land, centre, across, near, &mut out);
    for k in [-POST, POST] {
        let Some(g) = grounds[(k + POST) as usize] else { continue };
        let (x, z) = (centre[0] + across[0] * k, centre[1] + across[1] * k);
        for (dy, b) in [(1, block::FENCE_POST), (2, block::FENCE_POST), (3, block::BANNER_RED)] {
            if !is_ground(land, land.block(x, g + dy, z)) {
                out.push(Mark { at: [x, g + dy, z], block: b });
            }
        }
    }
    out
}

/// The finish gate at `finish` for a course from `start`, at ground near `near`:
/// the same painted line across the finish, a fence post at each end, and a
/// lintel of yellow paper lanterns from post to post, level, [`GATE_HEIGHT`] over
/// the highest ground under it. Returns the marks and the ground under the
/// finish, or `None` when the finish cell has no ground in reach (the caller
/// plants the plain beacon instead).
pub fn finish_gate(land: &impl Land, start: [i32; 2], finish: [i32; 2], near: i32) -> Option<(Vec<Mark>, i32)> {
    let (_, across) = axes(start, finish);
    let mut out = Vec::new();
    let grounds = line(land, finish, across, near, &mut out);
    let base = grounds[POST as usize]?;
    let top = grounds.iter().flatten().max().copied().unwrap_or(base) + GATE_HEIGHT;
    for k in -POST..=POST {
        let (x, z) = (finish[0] + across[0] * k, finish[1] + across[1] * k);
        if k.abs() == POST
            && let Some(g) = grounds[(k + POST) as usize]
        {
            for y in g + 1..top {
                if !is_ground(land, land.block(x, y, z)) {
                    out.push(Mark { at: [x, y, z], block: block::FENCE_POST });
                }
            }
        }
        if !is_ground(land, land.block(x, top, z)) {
            out.push(Mark { at: [x, top, z], block: block::PAPER_LANTERN_YELLOW });
        }
    }
    Some((out, base))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Grass ground at `y = 64` everywhere, with some cells changed.
    #[derive(Default)]
    struct Field(HashMap<[i32; 3], BlockId>);

    impl Land for Field {
        fn block(&self, x: i32, y: i32, z: i32) -> BlockId {
            self.0.get(&[x, y, z]).copied().unwrap_or(if y <= 64 { block::GRASS } else { block::AIR })
        }
        fn is_ground(&self, b: BlockId) -> bool {
            matches!(b, block::GRASS | block::DIRT | block::STONE | block::LIMESTONE | block::COAL_BLOCK)
        }
    }

    fn at(marks: &[Mark], c: [i32; 3]) -> Option<BlockId> {
        marks.iter().rev().find(|m| m.at == c).map(|m| m.block)
    }

    #[test]
    fn a_straight_course_gets_a_five_wide_line_across_it_with_a_flag_at_each_end() {
        let land = Field::default();
        let marks = start_line(&land, [0, 0], [0, 60], 64);
        // Along +z, so the line runs along x at z = LINE_AHEAD, flush with the ground.
        for (i, x) in (-HALF..=HALF).enumerate() {
            assert_eq!(at(&marks, [x, 64, LINE_AHEAD]), Some(LINE[i % 2]), "line cell {x}");
        }
        for x in [-POST, POST] {
            assert_eq!(at(&marks, [x, 64, LINE_AHEAD]), None, "no paint under a post");
            assert_eq!(at(&marks, [x, 65, LINE_AHEAD]), Some(block::FENCE_POST));
            assert_eq!(at(&marks, [x, 66, LINE_AHEAD]), Some(block::FENCE_POST));
            assert_eq!(at(&marks, [x, 67, LINE_AHEAD]), Some(block::BANNER_RED));
        }
        // Nothing stands on the runner's way, and nothing at the runner's start.
        assert!(marks.iter().all(|m| m.at[0].abs() == POST || m.at[1] <= 64 || m.block == block::AIR));
        assert!(marks.iter().all(|m| m.at[2] == LINE_AHEAD));
    }

    #[test]
    fn a_diagonal_course_crosses_the_line_in_its_middle_not_at_a_post() {
        let land = Field::default();
        for finish in [[700, 700], [200, 100], [-100, 200], [30, -400]] {
            let marks = start_line(&land, [0, 0], finish, 64);
            let (along, across) = axes([0, 0], finish);
            // Where the straight line to the finish crosses the line's row.
            let run = (finish[0] * along[0] + finish[1] * along[1]) as f32;
            let t = LINE_AHEAD as f32 / run;
            let cross = [finish[0] as f32 * t, finish[1] as f32 * t];
            for m in marks.iter().filter(|m| m.block == block::FENCE_POST) {
                let off = (m.at[0] as f32 - cross[0]) * across[0] as f32 + (m.at[2] as f32 - cross[1]) * across[1] as f32;
                assert!(off.abs() >= POST as f32 - 0.5, "{finish:?}: a post {off} across from the runner's way");
            }
            let painted = marks.iter().filter(|m| LINE.contains(&m.block)).count();
            assert_eq!(painted as i32, 2 * HALF + 1, "{finish:?}");
        }
    }

    #[test]
    fn plants_on_the_line_are_cleared_and_a_tree_or_water_is_left_alone() {
        // The same on every row a line may take, so it stays on the usual one.
        let mut land = Field::default();
        for &row in &AHEAD_TRIES {
            land.0.insert([0, 65, row], block::TALL_GRASS);
            land.0.insert([1, 64, row], block::WATER);
            // A wall of ground rising past the reach.
            for y in 65..=64 + REACH + 2 {
                land.0.insert([-1, y, row], block::STONE);
            }
        }
        let marks = start_line(&land, [0, 0], [0, 60], 64);
        assert_eq!(at(&marks, [0, 65, LINE_AHEAD]), Some(block::AIR), "the grass is cleared");
        assert_eq!(at(&marks, [0, 64, LINE_AHEAD]), Some(LINE[0]));
        assert!(marks.iter().all(|m| m.at[0] != 1 || m.at[2] != LINE_AHEAD), "water is not painted under");
        assert!(marks.iter().all(|m| m.at[0] != -1), "a cliff is not painted");
    }

    #[test]
    fn the_finish_gate_is_level_over_the_highest_ground_and_lays_the_same_cells_twice() {
        let mut land = Field::default();
        // A bump under one post.
        land.0.insert([2, 65, 60], block::DIRT);
        let (marks, base) = finish_gate(&land, [0, 0], [0, 60], 64).expect("ground at the finish");
        assert_eq!(base, 64);
        let top = 65 + GATE_HEIGHT;
        for x in -POST..=POST {
            assert_eq!(at(&marks, [x, top, 60]), Some(block::PAPER_LANTERN_YELLOW), "lintel {x}");
        }
        for x in [-POST, POST] {
            for y in 65..top {
                assert_eq!(at(&marks, [x, y, 60]), Some(block::FENCE_POST), "post {x} at {y}");
            }
        }
        assert_eq!(at(&marks, [2, 65, 60]), Some(LINE[0]), "the bump is painted, flush");
        // Written, then laid again (Try again): the same marks.
        let mut written = Field(land.0.clone());
        for m in &marks {
            written.0.insert(m.at, m.block);
        }
        let (again, base_again) = finish_gate(&written, [0, 0], [0, 60], 64).unwrap();
        assert_eq!(base_again, base);
        let cells = |v: &[Mark]| {
            let mut c: Vec<[i32; 3]> = v.iter().filter(|m| m.block != block::AIR).map(|m| m.at).collect();
            c.sort_unstable();
            c
        };
        assert_eq!(cells(&again), cells(&marks));
        let start = start_line(&land, [0, 0], [0, 60], 64);
        let mut written = Field(land.0.clone());
        for m in &start {
            written.0.insert(m.at, m.block);
        }
        assert_eq!(cells(&start_line(&written, [0, 0], [0, 60], 64)), cells(&start));
    }

    #[test]
    fn on_rough_ground_the_line_moves_to_the_nearest_level_row() {
        let mut land = Field::default();
        // A step up across the usual row: one cell of it a block higher.
        land.0.insert([1, 65, LINE_AHEAD], block::GRASS);
        let marks = start_line(&land, [0, 0], [0, 60], 64);
        let rows: Vec<i32> = marks.iter().filter(|m| LINE.contains(&m.block)).map(|m| m.at[2]).collect();
        assert_eq!(rows, vec![AHEAD_TRIES[1]; 5], "the line is laid on the next level row");
        // Nowhere level: the usual row, painted where it can be.
        let mut rough = Field::default();
        for &ahead in &AHEAD_TRIES {
            rough.0.insert([0, 65, ahead], block::GRASS);
        }
        let marks = start_line(&rough, [0, 0], [0, 60], 64);
        assert!(marks.iter().filter(|m| LINE.contains(&m.block)).all(|m| m.at[2] == LINE_AHEAD));
    }

    #[test]
    fn a_finish_in_water_gets_no_gate() {
        let mut land = Field::default();
        land.0.insert([0, 64, 60], block::WATER);
        assert!(finish_gate(&land, [0, 0], [0, 60], 64).is_none());
    }
    /// The game's own land: a paper lantern and a banner are solid opaque cubes,
    /// so the land itself counts them as ground (review 2, N1).
    struct GameLike(Field);

    impl Land for GameLike {
        fn block(&self, x: i32, y: i32, z: i32) -> BlockId {
            self.0.block(x, y, z)
        }
        fn is_ground(&self, b: BlockId) -> bool {
            self.0.is_ground(b) || b == block::PAPER_LANTERN_YELLOW || b == block::BANNER_RED
        }
    }

    fn write(land: &mut GameLike, marks: &[Mark]) {
        for m in marks {
            land.0 .0.insert(m.at, m.block);
        }
    }

    fn column(land: &GameLike, x: i32, z: i32) -> Vec<BlockId> {
        (60..=80).map(|y| land.block(x, y, z)).collect()
    }

    #[test]
    fn try_again_finds_the_first_ground_and_never_stacks_the_gate_or_the_flags() {
        let mut land = GameLike(Field::default());
        let (start, finish) = ([0, 0], [0, 60]);
        let first_line = start_line(&land, start, finish, 64);
        write(&mut land, &first_line);
        let (gate, base) = finish_gate(&land, start, finish, 64).expect("ground at the finish");
        write(&mut land, &gate);
        let before: Vec<Vec<BlockId>> =
            (-POST..=POST).flat_map(|x| [column(&land, x, 60), column(&land, x, LINE_AHEAD)]).collect();
        for _ in 0..3 {
            // What a retry reads under the finish: the ground, not the lintel.
            let near = finish_ground(80, |y| land.block(0, y, 60)).unwrap();
            assert_eq!(near, base, "the finish's ground is found under the lintel");
            let line = start_line(&land, start, finish, 64);
            write(&mut land, &line);
            let (again, b) = finish_gate(&land, start, finish, near).unwrap();
            assert_eq!(b, base);
            write(&mut land, &again);
            // Even read from the lintel itself, the gate is laid where it stands.
            let (from_top, b) = finish_gate(&land, start, finish, base + GATE_HEIGHT).unwrap();
            assert_eq!(b, base);
            write(&mut land, &from_top);
        }
        let after: Vec<Vec<BlockId>> =
            (-POST..=POST).flat_map(|x| [column(&land, x, 60), column(&land, x, LINE_AHEAD)]).collect();
        assert_eq!(after, before, "the gate and the flags are exactly as the first run laid them");
    }

    #[test]
    fn a_practice_beacon_laid_again_never_grows() {
        let mut land = GameLike(Field::default());
        for _ in 0..4 {
            let surf = finish_ground(80, |y| land.block(5, y, 9)).unwrap();
            assert_eq!(surf, 64);
            write(&mut land, &practice_beacon(5, surf, 9));
        }
        let lanterns = (60..=80).filter(|&y| land.block(5, y, 9) == block::PAPER_LANTERN_YELLOW).count();
        assert_eq!(lanterns, 3);
        // Under water too: the lanterns stand on the bed, as before.
        let mut wet = GameLike(Field::default());
        wet.0 .0.insert([0, 65, 0], block::WATER);
        assert_eq!(finish_ground(80, |y| wet.block(0, y, 0)), Some(64));
    }
}
