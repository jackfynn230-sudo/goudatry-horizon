//! Snow drifts and pressure ridges on the giant icebergs' crowns (Java
//! `EpicArcticAccents`).
//!
//! In 26 chunks in 100, a scene is tried at one column 5 to 10 blocks into the
//! chunk: a snow drift (a 5 by 3 cross, one block of snow) or a pressure ridge
//! (a 5-block line of packed ice, one block in four blue, two blocks high in
//! the middle three), along x or z. It stands only where every column it
//! covers is a Colossal Arctic iceberg crown (packed, blue or snow ice more
//! than 3 blocks over the water) within a block of the root's height, and is
//! placed whole: every cell goes into air, inside the chunk.


use super::{Ice, SEA};
use crate::terrain::geography::{MAX_Y, MIN_Y};
use crate::terrain::noise::mix;

/// One block of a scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub ice: Ice,
}

/// Java `n`: `h` mod `bound`, unsigned.
#[inline]
fn n(h: u64, bound: u64) -> u64 {
    h % bound
}

/// The scene of chunk (cx, cz), if any. `crown(x, z)` is the column's top
/// crown block (`y`, material), `None` where the column is no Arctic crown;
/// `free(x, y, z)` says whether a cell is still air once the shelf is in.
pub fn scene(
    seed: u64,
    cx: i32,
    cz: i32,
    crown: impl Fn(i32, i32) -> Option<(i32, Ice)>,
    free: impl Fn(i32, i32, i32) -> bool,
) -> Vec<Cell> {
    if (cx as i64 * 16).abs() >= 29_999_920 || (cz as i64 * 16).abs() >= 29_999_920 {
        return Vec::new();
    }
    let h = mix(seed ^ 0x4152_4354_4943_3139 ^ mix((cx as i64).wrapping_mul(71933) as u64) ^ mix((cz as i64).wrapping_mul(39317) as u64));
    if n(h, 100) >= 26 {
        return Vec::new();
    }
    let x = cx * 16 + 5 + n(mix(h ^ 11), 6) as i32;
    let z = cz * 16 + 5 + n(mix(h ^ 23), 6) as i32;
    let Some((root, _)) = crown(x, z) else { return Vec::new() };
    let drift = n(mix(h ^ 37), 2) == 0;
    let along = n(mix(h ^ 51), 2) == 0;
    let mut cells = Vec::new();
    for u in -2i32..=2 {
        for v in -1i32..=1 {
            if (u.abs() == 2 && v != 0) || (!drift && v != 0) {
                continue;
            }
            let (xx, zz) = if along { (x + u, z + v) } else { (x + v, z + u) };
            let Some((y, _)) = crown(xx, zz) else { return Vec::new() };
            if (y - root).abs() > 1 {
                return Vec::new();
            }
            let height = if drift { 1 } else if u.abs() < 2 { 2 } else { 1 };
            for dy in 1..=height {
                let ice = if drift {
                    Ice::Snow
                } else if n(mix(h ^ u as i64 as u64), 4) == 0 {
                    Ice::Blue
                } else {
                    Ice::Packed
                };
                cells.push(Cell { x: xx, y: y + dy, z: zz, ice });
            }
        }
    }
    // Java `finish`, then the native session's air check.
    let (min_x, min_z) = (cx * 16, cz * 16);
    let fits = cells.iter().all(|c| {
        (min_x..=min_x + 15).contains(&c.x)
            && (min_z..=min_z + 15).contains(&c.z)
            && c.y > MIN_Y + 3
            && c.y < MAX_Y - 2
            && free(c.x, c.y, c.z)
    });
    if !fits || cells.is_empty() {
        return Vec::new();
    }
    cells
}

/// Whether a band's top block can carry a scene: packed, blue or snow ice more
/// than 3 blocks over the water.
pub fn crown_block(ice: Ice, to: i32) -> bool {
    matches!(ice, Ice::Packed | Ice::Blue | Ice::Snow) && to > SEA + 3
}
