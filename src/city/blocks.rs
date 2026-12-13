//! The city's block key table (`CityBlocks`, spec §8.6).
//!
//! Writers name blocks as strings with optional properties, such as
//! `"minecraft:oak_stairs[facing=east,half=bottom]"` or
//! `"goudatry:city_bench[facing=north]"`. Each writer module exports
//! `pub const BLOCKS: &[&str]` listing every string it may write, and
//! `registry::BLOCK_LISTS` collects them. The table is built once: sorted,
//! deduplicated, with every rotation of every rotatable string added (see
//! [`rotate_name`]), so a writer can author in a local frame and turn the result.
//!
//! Keys are requested once at registration ([`CityBlocks::request`], like
//! `decor::Keys`), and each piece resolves the states it uses once (`chunk`).

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use mod_api::{BlockKey, Registrar};

use super::registry::BLOCK_LISTS;
use super::types::{Dir, Rot};
use crate::terrain::landforms::{block_id, block_properties};

/// Blocks the chunk driver itself needs.
pub const BLOCKS: &[&str] = &["minecraft:air", "minecraft:cave_air", "minecraft:water", "minecraft:stone", "minecraft:stone_bricks"];

/// A listed block string, by its index in the table. Cheap to copy; cache it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Blk(pub(super) u16);

impl Blk {
    /// The listed string this handle names.
    pub fn name(self) -> &'static str {
        &table().names[self.0 as usize]
    }

    /// The same block turned by `rot` (facing, axis, rail shape and side properties follow).
    pub fn rotated(self, rot: Rot) -> Blk {
        Blk(table().rotations[self.0 as usize][rot.turns() as usize])
    }
}

/// The handle of a listed block string, or `None` if no `BLOCKS` list holds it.
pub fn id(name: &str) -> Option<Blk> {
    let t = table();
    t.index.get(name).or_else(|| t.index.get(&rotate_name(name, Rot::R0))).map(|&i| Blk(i))
}

/// Air, always listed.
pub fn air() -> Blk {
    id("minecraft:air").expect("the core list holds air")
}

pub(super) struct Table {
    pub(super) names: Vec<String>,
    index: HashMap<String, u16>,
    /// By index: the handle turned by 0, 1, 2 and 3 quarter turns.
    rotations: Vec<[u16; 4]>,
}

pub(super) fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut names: Vec<String> = Vec::new();
        for list in BLOCK_LISTS {
            for &name in *list {
                let name = name.trim();
                for rot in Rot::ALL {
                    names.push(rotate_name(name, rot));
                }
            }
        }
        names.sort_unstable();
        names.dedup();
        assert!(names.len() < u16::MAX as usize, "city block table: too many block strings");
        let index: HashMap<String, u16> = names.iter().enumerate().map(|(i, n)| (n.clone(), i as u16)).collect();
        // Turning a listed rotation gives another listed rotation; fall back to the
        // block itself rather than panic should a property defeat that.
        let rotations = names
            .iter()
            .enumerate()
            .map(|(i, n)| Rot::ALL.map(|rot| index.get(&rotate_name(n, rot)).copied().unwrap_or(i as u16)))
            .collect();
        Table { names, index, rotations }
    })
}

/// A block string turned by `rot`: `facing` (horizontal values), `axis` (x and z
/// swap on odd turns), rail `shape`s, and the side properties `north`/`east`/
/// `south`/`west` follow the turn. Property order is kept; spaces are dropped, so
/// `R0` gives the table's normal form.
pub fn rotate_name(name: &str, rot: Rot) -> String {
    let name = name.trim();
    let Some((id, _)) = name.split_once('[') else { return name.to_string() };
    let id = id.trim();
    let props = block_properties(name);
    let turned: Vec<String> = props
        .iter()
        .map(|&(k, v)| {
            if let Some(d) = Dir::parse(k) {
                // A side property moves to the turned side.
                format!("{}={v}", d.rotate(rot).name())
            } else {
                let v = match k {
                    "facing" => Dir::parse(v).map_or_else(|| v.to_string(), |d| d.rotate(rot).name().to_string()),
                    "axis" if rot.swaps_axes() => match v {
                        "x" => "z".to_string(),
                        "z" => "x".to_string(),
                        _ => v.to_string(),
                    },
                    "shape" => rotate_rail_shape(v, rot),
                    _ => v.to_string(),
                };
                format!("{k}={v}")
            }
        })
        .collect();
    format!("{id}[{}]", turned.join(","))
}

/// A rail `shape` turned by `rot`; any other shape (stairs' `inner_left`...) is kept.
fn rotate_rail_shape(v: &str, rot: Rot) -> String {
    let turn = |w: &str| Dir::parse(w).map(|d| d.rotate(rot));
    if let Some(d) = v.strip_prefix("ascending_").and_then(turn) {
        return format!("ascending_{}", d.name());
    }
    let Some((a, b)) = v.split_once('_') else { return v.to_string() };
    let (Some(a), Some(b)) = (turn(a), turn(b)) else { return v.to_string() };
    let ns = |d: Dir| matches!(d, Dir::North | Dir::South);
    match (ns(a), ns(b)) {
        (true, true) => "north_south".to_string(),
        (false, false) => "east_west".to_string(),
        // Curves name their north/south side first.
        (true, false) => format!("{}_{}", a.name(), b.name()),
        (false, true) => format!("{}_{}", b.name(), a.name()),
    }
}

/// The block keys of every table entry, requested once at registration.
#[derive(Clone, Debug)]
pub struct CityBlocks(Arc<Vec<BlockKey>>);

impl CityBlocks {
    pub fn request(r: &mut dyn Registrar) -> Self {
        let mut by_id: HashMap<&str, BlockKey> = HashMap::new();
        let keys = table().names.iter().map(|n| *by_id.entry(block_id(n)).or_insert_with(|| r.block_key(block_id(n)))).collect();
        Self(Arc::new(keys))
    }

    pub fn key(&self, b: Blk) -> BlockKey {
        self.0[b.0 as usize]
    }
}
