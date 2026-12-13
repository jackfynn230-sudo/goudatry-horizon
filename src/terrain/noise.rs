//! Seeded, stateless noise for the terrain core.
//!
//! Everything here is a pure function of a salt and a position, so any worldgen
//! worker thread can call it at any time and get the same answer.

use super::fmath::Portable;

/// SplitMix64 finaliser: turns any 64-bit value into a well-mixed one.
#[inline]
pub fn mix(mut h: u64) -> u64 {
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

/// A salt for one named field of one world: keeps every field independent.
#[inline]
pub fn salt(seed: u64, field: u64) -> u64 {
    mix(seed ^ mix(field))
}

/// Hash of an integer lattice point, uniform in [-1, 1).
#[inline]
pub fn lattice(salt: u64, x: i64, z: i64) -> f64 {
    let h = mix(
        salt ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F),
    );
    ((h >> 11) as f64) * (1.0 / (1u64 << 53) as f64) * 2.0 - 1.0
}

/// Hash of an integer lattice point, uniform in [0, 1).
#[inline]
pub fn unit(salt: u64, x: i64, z: i64) -> f64 {
    0.5 + 0.5 * lattice(salt, x, z)
}

#[inline]
pub fn clamp01(n: f64) -> f64 {
    n.clamp(0.0, 1.0)
}

/// Smoothstep on [0, 1].
#[inline]
pub fn smooth(n: f64) -> f64 {
    n * n * (3.0 - 2.0 * n)
}

/// Linear remap of `n` from [`lo`, `hi`] to [0, 1], clamped and smoothed.
#[inline]
pub fn ramp(n: f64, lo: f64, hi: f64) -> f64 {
    smooth(clamp01((n - lo) / (hi - lo)))
}

/// Bilinear value noise with smoothstep fade, in [-1, 1]. One lattice cell per unit.
pub fn value(salt: u64, x: f64, z: f64) -> f64 {
    let fx = x.floor();
    let fz = z.floor();
    let (ix, iz) = (fx as i64, fz as i64);
    let u = smooth(x - fx);
    let v = smooth(z - fz);
    let a = lattice(salt, ix, iz);
    let b = lattice(salt, ix + 1, iz);
    let c = lattice(salt, ix, iz + 1);
    let d = lattice(salt, ix + 1, iz + 1);
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}

/// Hash of an integer 3-D lattice point, uniform in [-1, 1).
#[inline]
pub fn lattice3(salt: u64, x: i64, y: i64, z: i64) -> f64 {
    let h = mix(
        salt ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (y as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
            ^ (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F),
    );
    ((h >> 11) as f64) * (1.0 / (1u64 << 53) as f64) * 2.0 - 1.0
}

/// Trilinear value noise with smoothstep fade, in [-1, 1]. One lattice cell per unit.
pub fn value3(salt: u64, x: f64, y: f64, z: f64) -> f64 {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (ix, iy, iz) = (fx as i64, fy as i64, fz as i64);
    let (u, v, w) = (smooth(x - fx), smooth(y - fy), smooth(z - fz));
    let plane = |iy: i64| {
        let a = lattice3(salt, ix, iy, iz);
        let b = lattice3(salt, ix + 1, iy, iz);
        let c = lattice3(salt, ix, iy, iz + 1);
        let d = lattice3(salt, ix + 1, iy, iz + 1);
        a + (b - a) * u + (c - a) * w + (a - b - c + d) * u * w
    };
    let low = plane(iy);
    low + (plane(iy + 1) - low) * v
}

/// 3-D value noise at block coordinates, rotated in the horizontal plane so its
/// lattice never lines up with the world axes. `size` is the horizontal feature
/// size in blocks, `tall` the vertical one.
#[inline]
pub fn field3(salt: u64, x: f64, y: f64, z: f64, size: f64, tall: f64) -> f64 {
    let rx = x * COS - z * SIN;
    let rz = x * SIN + z * COS;
    value3(salt, rx / size, y / tall, rz / size)
}

/// Value noise sampled at block coordinates with a feature size in blocks.
#[inline]
pub fn field(salt: u64, x: f64, z: f64, size: f64) -> f64 {
    value(salt, x / size, z / size)
}

/// Value noise in [0, 1] at a feature size in blocks.
#[inline]
pub fn field01(salt: u64, x: f64, z: f64, size: f64) -> f64 {
    0.5 + 0.5 * field(salt, x, z, size)
}

// Rotation of about 37 degrees, so lattice rows never line up with the world axes.
const COS: f64 = 0.8;
const SIN: f64 = 0.6;
/// Standard deviation of the three-octave sum in [`regional`].
const OCTAVE_SIGMA: f64 = 0.2807;

/// A smooth, irregular regional field in [-1, 1]: rotated, domain-warped,
/// three octaves, then flattened so every value range covers an even share of
/// the world (the distribution of `-cos(pi * u)` for uniform `u`). Thresholds
/// on it therefore select predictable fractions of the map.
pub fn regional(salt: u64, x: f64, z: f64, size: f64) -> f64 {
    let rx = x * COS - z * SIN;
    let rz = x * SIN + z * COS;
    let warp_size = size * 0.7;
    let warp = size * 0.35;
    let wx = rx + warp * value(salt ^ 0x5741_5250_58, rx / warp_size, rz / warp_size);
    let wz = rz + warp * value(salt ^ 0x5741_5250_5A, rx / warp_size, rz / warp_size);
    let n = (value(salt, wx / size, wz / size)
        + 0.5 * value(salt ^ 0x4F43_5441_5645_3249, wx * 2.0 / size, wz * 2.0 / size)
        + 0.25 * value(salt ^ 0x4F43_5441_5645_3349, wx * 4.0 / size, wz * 4.0 / size))
        / 1.75;
    let u = normal_cdf(n / OCTAVE_SIGMA);
    -(std::f64::consts::PI * u).pcos()
}

/// Standard normal CDF (Abramowitz-Stegun 7.1.26, error under 1e-6).
pub fn normal_cdf(t: f64) -> f64 {
    let a = t.abs() * std::f64::consts::FRAC_1_SQRT_2;
    let k = 1.0 / (1.0 + 0.327_591_1 * a);
    let poly = ((((1.061_405_429 * k - 1.453_152_027) * k + 1.421_413_741) * k - 0.284_496_736) * k
        + 0.254_829_592)
        * k;
    let erf = 1.0 - poly * (-a * a).pexp();
    if t >= 0.0 { 0.5 + 0.5 * erf } else { 0.5 - 0.5 * erf }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_noise_is_bounded_and_continuous() {
        let s = salt(42, 1);
        let mut prev = value(s, 0.0, 0.0);
        for i in 1..10_000 {
            let x = i as f64 * 0.01;
            let n = value(s, x, x * 0.37);
            assert!((-1.0..=1.0).contains(&n));
            assert!((n - prev).abs() < 0.1, "jump at {x}");
            prev = n;
        }
    }

    #[test]
    fn regional_covers_its_range_evenly() {
        let s = salt(7, 2);
        let mut below = 0;
        let total = 40_000;
        for i in 0..total {
            let x = (i % 200) as f64 * 977.0;
            let z = (i / 200) as f64 * 1013.0;
            if regional(s, x, z, 12_000.0) < 0.0 {
                below += 1;
            }
        }
        let share = below as f64 / total as f64;
        assert!((0.4..0.6).contains(&share), "share below zero was {share}");
    }
}
