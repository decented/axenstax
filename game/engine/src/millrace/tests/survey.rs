//! Optional geography check. This asks the pinned generator about the wider
//! landscape without generating an extra column. The close map reads real
//! blocks from the same nine columns used by the first load.

use super::*;
use crate::biome::{Biome, SEA_LEVEL};

#[test]
#[ignore = "review the v4 watershed and real starting terrain with --nocapture"]
fn millrace_geography_survey() {
    let h = generated();
    let s = &h.server;
    let mut coast = Vec::new();
    eprintln!(
        "Local east x and north n. Wide map samples every four blocks. O ocean, B beach, r river, ~ other water, ^ high ground, + spawn."
    );
    for n in (-128..=128).rev().step_by(4) {
        let mut line = String::new();
        for x in (-128..=128).step_by(4) {
            let (wx, _, wz) = cell((x, 0, n));
            let top = s.biome_gen.surface_y(wx, wz);
            let biome = s.biome_gen.biome_at(wx, wz);
            let mark = match biome {
                Biome::Ocean | Biome::DeepOcean if top < SEA_LEVEL => {
                    coast.push((x * x + n * n, x, n));
                    'O'
                }
                Biome::Beach => 'B',
                Biome::River if top < SEA_LEVEL => 'r',
                _ if top < SEA_LEVEL => '~',
                _ if top > ORIGIN.1 + 10 => '^',
                _ => '.',
            };
            line.push(if (x, n) == (0, 0) { '+' } else { mark });
        }
        eprintln!("{n:>4} {line}");
    }
    eprintln!(
        "Nearest sampled ocean (squared range, east, north): {:?}",
        coast.iter().min()
    );
    let columns = chunk_stream::spawn_pregen_columns(&s.world, &s.biome_gen);
    eprintln!("Generated columns {columns:?}");
    for map in ["solid ground", "features"] {
        eprintln!(
            "{map}: 0 is y55, 9 y64, A y65, C y67, Z y90; ~ water, T trunk, l canopy, b other obstruction, x occupied"
        );
        eprintln!("     x  -23     -15       -5   0    5        15       24");
        for n in (-25..=22).rev() {
            let mut line = String::new();
            for x in -23..=24 {
                let (wx, _, wz) = cell((x, 0, n));
                let at = |y| s.world.get_block(wx, y, wz);
                let top = s.world.column_top_y(wx, wz);
                let ground = (1..=top)
                    .rev()
                    .find(|&y| {
                        let id = at(y);
                        s.registry.is_solid(id) && !block::is_any_log_block(id) && !block::is_any_leaves(id)
                    })
                    .unwrap_or(0);
                line.push(if map == "solid ground" {
                    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"
                        .get((ground - 55) as usize)
                        .copied()
                        .unwrap_or(b'?') as char
                } else if (ground + 1..=top).any(|y| at(y) == block::WATER) {
                    '~'
                } else if (ground + 1..=top).any(|y| block::is_any_log_block(at(y))) {
                    'T'
                } else if spawn_safety::surface_feet(&s.world, &s.registry, wx, wz).is_none() {
                    'x'
                } else if (ground + 1..=top).any(|y| block::is_any_leaves(at(y))) {
                    'l'
                } else if (ground + 1..=top).any(|y| at(y) != block::AIR) {
                    'b'
                } else {
                    '.'
                });
            }
            eprintln!("{n:>4}   {line}");
        }
    }
    eprintln!("Block entities {:?}", s.world.block_entities.keys().collect::<Vec<_>>());
}
