//! Integer hashing and the small numeric helpers the spec's formulas use
//! (spec terminology, §8.4). Never `std` hashers, never platform maths: use
//! `crate::terrain::fmath::Portable` for anything transcendental.
#![allow(dead_code)] // Helpers for the plan core and the writers, landing before them.

/// SplitMix64's finalizer (the spec's `mix64`).
#[inline]
pub fn mix64(z: u64) -> u64 {
    crate::terrain::noise::mix(z)
}

/// The golden-ratio multiplier (spec `0x9E3779B97F4A7C15`).
pub const K1: u64 = 0x9E37_79B9_7F4A_7C15;
/// The second lattice multiplier (spec `0xC2B2AE3D27D4EB4F`).
pub const K2: u64 = 0xC2B2_AE3D_27D4_EB4F;

/// `mix64(seed ^ a*K1 ^ b*K2 ^ salt)`, the spec's usual lattice hash.
#[inline]
pub fn hash2(seed: u64, a: i64, b: i64, salt: u64) -> u64 {
    mix64(seed ^ (a as u64).wrapping_mul(K1) ^ (b as u64).wrapping_mul(K2) ^ salt)
}

/// `unit(h) = (h >>> 11) * 2^-53`, in [0, 1).
#[inline]
pub fn unit(h: u64) -> f64 {
    (h >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

/// Java's `Math.floorMod` for a hash taken as a signed long.
#[inline]
pub fn floor_mod(h: u64, n: i64) -> i64 {
    (h as i64).rem_euclid(n)
}

/// `t*t*(3-2t)` on `t` clamped to [0, 1].
#[inline]
pub fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
