//! Shared pieces of the water-life families (`kelp`, `seagrass`, `sea_pickle`,
//! `coral`, `floor_accents`): Java's water depths and the sea biome groups.
//!
//! **Depths.** Java's `EpicLodSurface.Column` gave two depths. `visibleTopY -
//! floorY` is the number of water blocks over the floor: here
//! [`ColumnInfo::water_depth`](super::ColumnInfo::water_depth), or [`depth`] for
//! a probed column. `lakeDepth` is the geography's own water depth over the
//! unrounded floor ([`lake_depth`]); the coral heads use it.
//!
//! **Biomes.** Region biomes are never sea biomes here: the regions decorate
//! themselves, so every water-life family leaves their columns alone.


use super::super::biomes::{
    base_of, family, family_of, is_region, Family, BEACH, DEEP_FROZEN_OCEAN, DEEP_OCEAN, FROZEN_OCEAN, OCEAN,
    STONY_SHORE, WARM_OCEAN,
};
use super::super::Sample;
use super::sites::Probe;

/// Java's `lakeDepth` (`GeographicModel.Sample.waterDepth`): the water surface
/// over the unrounded floor, 0 when dry.
pub fn lake_depth(s: &Sample) -> f64 {
    s.water_y.map_or(0.0, |w| (w - s.floor_y).max(0.0))
}

/// The water blocks over a probed column's floor (Java `visibleTopY -
/// floorY`), if water stands there.
pub fn depth(p: &Probe) -> Option<i32> {
    if !p.wet {
        return None;
    }
    p.sample.water_y.map(|w| (w.ceil() as i32 - 1 - p.floor).max(0))
}

/// Java's `water(column)` for an ocean column: open sea over the floor, not a
/// waterfall curtain.
pub fn open_sea(p: &Probe) -> bool {
    p.sample.ocean() && p.wet && p.sample.falling_from.is_none()
}

/// A sea biome of ours (not a region's): every ocean, deep, frozen, cold,
/// lukewarm and warm one, and the Colossal Arctic.
pub fn sea(b: u16) -> bool {
    if is_region(b) {
        return false;
    }
    matches!(base_of(b), OCEAN | DEEP_OCEAN | FROZEN_OCEAN | WARM_OCEAN | DEEP_FROZEN_OCEAN)
        || matches!(
            family_of(b),
            Some(
                Family::ColdOcean
                    | Family::LukewarmOcean
                    | Family::DeepColdOcean
                    | Family::DeepLukewarmOcean
                    | Family::ColossalArctic
            )
        )
}

/// A shore biome, whose quarts can hold sea columns along the coast.
pub fn shore(b: u16) -> bool {
    !is_region(b) && (matches!(base_of(b), BEACH | STONY_SHORE) || b == family(Family::SnowyBeach))
}

/// The warm seas: every sea whose temperature can pass the coral's 0.75 (the
/// warm ocean over 0.80, lukewarm and deep lukewarm over 0.70).
pub fn warm_sea(b: u16) -> bool {
    !is_region(b)
        && (base_of(b) == WARM_OCEAN
            || matches!(family_of(b), Some(Family::LukewarmOcean | Family::DeepLukewarmOcean)))
}

/// Java's frozen seas (`biomeId` holding `frozen_ocean`, or the Colossal
/// Arctic).
pub fn frozen(b: u16) -> bool {
    !is_region(b)
        && (matches!(base_of(b), FROZEN_OCEAN | DEEP_FROZEN_OCEAN) || family_of(b) == Some(Family::ColossalArctic))
}
