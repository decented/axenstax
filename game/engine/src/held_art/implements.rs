//! 32-row working tools. The origin is the hand, not the middle of the
//! artwork. X runs from poll to cutting edge and Y from butt to point.
//! A box takes the left, right, bottom and top grid lines, then its depth.
use super::{HandSide, Mat3, SURFACE, ToolType, Vec3, Vertex, item_model};

const ASH: u32 = 0;
const HIDE: u32 = 5;
const BRASS: u32 = 7;
const DARK: u32 = 8;
const WRAP: u32 = 9;

struct Tool {
    verts: Vec<Vertex>,
    tier: u32,
}

impl Tool {
    fn block(&mut self, [l, r, b, t]: [i32; 4], depth: i32, surface: u32) {
        let layer = SURFACE + surface;
        let centre = Vec3::new((l + r) as f32, (b + t) as f32, 0.) * 0.5;
        let size = Vec3::new((r - l) as f32, (t - b) as f32, depth as f32);
        let start = self.verts.len();
        item_model::push_cuboid(&mut self.verts, centre, size, layer, layer, layer);
        // Use the same part of the grain across adjoining courses. A honed
        // single-voxel cutting edge catches the highlight in the tier tile.
        for v in &mut self.verts[start..] {
            if v.normal[2] != 0. {
                let [x, y, _] = v.position;
                v.uv = if depth == 1 {
                    [(11. - y * 0.12 + x * 0.04) / 32., (28. - y) / 64.]
                } else {
                    [(x + 14.) / 32., (27. - y) / 32.]
                };
            }
        }
    }

    fn blade(&mut self, courses: &[[i32; 5]]) {
        for &[l, r, b, t, d] in courses {
            self.block([l, r, b, t], d, self.tier);
        }
    }

    fn haft(&mut self, socket_base: i32) {
        // Separate courses keep the bindings and the wood from sharing
        // coplanar sides, especially when the head is seen edge-on.
        self.block([-1, 1, 3, socket_base], 2, ASH);
        self.block([-1, 1, -5, -4], 3, BRASS);
        self.grip(-4);
    }

    fn grip(&mut self, start: i32) {
        for y in start..3 {
            if matches!(y, -3 | 0 | 2) {
                self.block([-1, 1, y, y + 1], 4, WRAP);
            } else {
                self.block([-1, 1, y, y + 1], 3, HIDE);
            }
        }
    }

    fn socket(&mut self, y: i32) {
        self.block([-2, 2, y - 3, y + 3], 5, DARK);
        self.block([-1, 1, y - 2, y + 2], 6, self.tier);
        self.block([-1, 1, y - 1, y + 1], 7, BRASS);
    }

    fn axe(&mut self) {
        self.haft(16);
        // Squared poll, cheek, hollow under the beard and flared cutting bit.
        self.blade(&[
            [-5, -2, 18, 23, 4],
            [2, 5, 18, 23, 4],
            [5, 7, 17, 24, 4],
            [7, 8, 15, 25, 3],
            [8, 10, 13, 26, 3],
            [10, 11, 12, 27, 2],
            [11, 12, 13, 26, 1],
            [12, 13, 15, 24, 1],
            [9, 10, 11, 13, 1],
        ]);
        self.socket(21);
        self.block([-1, 1, 16, 18], 3, BRASS);
    }

    fn pick(&mut self) {
        self.haft(19);
        for sign in [-1, 1] {
            // A broad arched crown, two stepped cheeks, narrowing steel tips.
            for [a, b, lo, hi, d] in [
                [2, 6, 22, 26, 4],
                [6, 9, 21, 25, 3],
                [9, 11, 20, 24, 3],
                [11, 12, 19, 23, 2],
                [12, 13, 18, 22, 2],
                [13, 14, 17, 20, 1],
            ] {
                let (l, r) = if sign < 0 { (-b, -a) } else { (a, b) };
                self.block([l, r, lo, hi], d, self.tier);
            }
        }
        self.socket(24);
        self.block([-1, 1, 19, 21], 3, BRASS);
    }

    fn spade(&mut self) {
        // D grip with daylight through it. The shaft terminates in a raised
        // socket and a rib between two broad shoulders with folded sides.
        self.block([-1, 1, 0, 13], 2, ASH);
        self.block([-4, 4, -5, -4], 4, ASH);
        for x in [-4, 3] {
            self.block([x, x + 1, -4, 0], 2, ASH);
        }
        self.block([-3, 3, -1, 0], 2, ASH);
        self.blade(&[
            [-5, 5, 16, 24, 2],
            [-6, -5, 16, 23, 4],
            [5, 6, 16, 23, 4],
            [-5, 5, 24, 25, 1],
            [-4, 4, 25, 26, 1],
            [-2, 2, 26, 27, 1],
            [-2, 2, 15, 18, 4],
            [-1, 1, 18, 22, 3],
        ]);
        self.block([-1, 1, 13, 14], 3, DARK);
        self.block([-1, 1, 14, 15], 4, BRASS);
    }

    fn sword(&mut self) {
        self.grip(-3);
        self.block([-2, 2, -5, -3], 4, BRASS);
        self.block([-1, 1, -5, -4], 5, DARK);
        self.block([-5, 5, 3, 5], 3, BRASS);
        for x in [-6, 4] {
            self.block([x, x + 2, 2, 4], 4, BRASS);
        }
        self.block([-2, 2, 3, 6], 4, BRASS);
        self.block([-1, 1, 4, 5], 5, self.tier);
        // A long double edge, raised spine and a stepped diamond point.
        self.blade(&[
            [-2, -1, 5, 22, 1],
            [1, 2, 5, 22, 1],
            [-1, 1, 6, 24, 2],
            [-1, 1, 24, 26, 1],
            [0, 1, 26, 27, 1],
        ]);
    }

    fn hoe(&mut self) {
        self.haft(21);
        self.blade(&[
            [2, 7, 23, 26, 3],
            [7, 9, 22, 25, 3],
            [9, 11, 20, 24, 4],
            [9, 11, 17, 20, 8],
            [10, 11, 16, 17, 8],
        ]);
        self.socket(24);
    }

    fn scythe(&mut self) {
        self.haft(21);
        self.block([-5, -1, 8, 10], 2, ASH);
        self.block([-6, -4, 7, 12], 3, HIDE);
        self.block([-2, 2, 8, 10], 3, BRASS);
        self.blade(&[
            [2, 7, 22, 27, 3],
            [7, 10, 21, 26, 3],
            [10, 12, 20, 25, 2],
            [12, 14, 19, 24, 2],
            [14, 15, 18, 22, 2],
            [15, 16, 16, 21, 1],
            [16, 17, 14, 19, 1],
            [17, 18, 11, 16, 1],
        ]);
        self.socket(24);
    }
}

pub(crate) fn scythe_icon(tier: u16) -> Vec<Vertex> {
    let mut tool = Tool {
        verts: Vec::new(),
        tier: u32::from(tier),
    };
    tool.scythe();
    tool.verts
}

pub(super) fn working_tool(kind: ToolType, tier: u16, side: HandSide) -> Vec<Vertex> {
    let mut tool = Tool {
        verts: Vec::with_capacity(24 * 36),
        tier: u32::from(tier.min(4)),
    };
    // The bit leads the swing. Show the flat of a blade and turn the
    // striking tools further into the blow so the heel clears the wrist.
    let (length, yaw) = match kind {
        ToolType::Axe => {
            tool.axe();
            (0.81, 71_f32)
        }
        ToolType::Pickaxe => {
            tool.pick();
            (0.83, 72.)
        }
        ToolType::Sword => {
            tool.sword();
            (0.99, 24.)
        }
        ToolType::Shovel => {
            tool.spade();
            (0.88, 26.)
        }
        ToolType::Hoe => {
            tool.hoe();
            (0.84, 73.)
        }
        ToolType::Scythe => {
            tool.scythe();
            (0.94, 67.)
        }
        _ => unreachable!(),
    };
    let turn = Mat3::from_rotation_x(-0.23) * Mat3::from_rotation_y(side.sign() * yaw.to_radians());
    let mirror = Vec3::new(side.sign(), 1., 1.);
    for tri in tool.verts.as_chunks_mut::<3>().0 {
        if side == HandSide::Left {
            tri.swap(1, 2);
        }
        for v in tri {
            v.position = (turn * (Vec3::from(v.position) * mirror) * (length / 32.)).to_array();
            v.normal = (turn * (Vec3::from(v.normal) * mirror)).to_array();
        }
    }
    tool.verts
}
