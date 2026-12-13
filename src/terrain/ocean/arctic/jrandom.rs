//! `java.util.Random`, bit for bit, for the Java pieces whose shapes come from a
//! seeded `Random` stream (the vanilla iceberg geometry, the owned iceberg,
//! ice-spike and ice-patch sites). Pure integer maths, so every platform draws
//! the same numbers.
//!
//! [`JavaRandom::native`] is the 26.1.2 `BitRandomSource` flavour the Java
//! iceberg shape used: its `nextDouble` multiplies by a *float* literal, so the
//! result is rounded to `f32` before it widens back.


const MULTIPLIER: u64 = 0x5_DEEC_E66D;
const ADDEND: u64 = 0xB;
const MASK: u64 = (1 << 48) - 1;

#[derive(Clone, Debug)]
pub struct JavaRandom {
    seed: u64,
    /// `nextDouble` rounds through `f32` (Java's `NativeRandom`).
    float_double: bool,
}

impl JavaRandom {
    /// `new Random(seed)`.
    pub fn new(seed: i64) -> Self {
        Self { seed: (seed as u64 ^ MULTIPLIER) & MASK, float_double: false }
    }

    /// `new NativeRandom(seed)`: `nextDouble` rounded to `f32`.
    pub fn native(seed: i64) -> Self {
        Self { float_double: true, ..Self::new(seed) }
    }

    /// `next(bits)`.
    fn next(&mut self, bits: u32) -> i32 {
        self.seed = self.seed.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
        (self.seed >> (48 - bits)) as u32 as i32
    }

    /// `nextInt(bound)`, `bound > 0`.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        debug_assert!(bound > 0, "nextInt bound must be positive");
        let bound = bound.max(1);
        let mut r = self.next(31);
        let m = bound - 1;
        if bound & m == 0 {
            return ((bound as i64 * r as i64) >> 31) as i32;
        }
        let mut u = r;
        loop {
            r = u % bound;
            if u.wrapping_sub(r).wrapping_add(m) >= 0 {
                return r;
            }
            u = self.next(31);
        }
    }

    /// `nextLong()`.
    pub fn next_long(&mut self) -> i64 {
        ((self.next(32) as i64) << 32).wrapping_add(self.next(32) as i64)
    }

    /// `nextBoolean()`.
    pub fn next_bool(&mut self) -> bool {
        self.next(1) != 0
    }

    /// `nextFloat()`.
    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 / (1u32 << 24) as f32
    }

    /// `nextDouble()` (through `f32` for [`JavaRandom::native`]).
    pub fn next_double(&mut self) -> f64 {
        let hi = (self.next(26) as i64) << 27;
        let d = (hi + self.next(27) as i64) as f64 * (1.0 / (1u64 << 53) as f64);
        if self.float_double { d as f32 as f64 } else { d }
    }
}
