//! Portable floating-point maths for the terrain.
//!
//! The land shape is a density function: chunk fill on the server, far terrain on
//! each client and structure heights must all compute the same bits, on Windows,
//! Linux and every CPU. Rust's `f64::sin` and friends call the platform's libm,
//! which can differ in the last bit between systems. These wrappers use the SDK's
//! StrictMath (fdlibm in pure Rust), which gives identical bits everywhere.
//!
//! `+ - * /`, `sqrt`, `floor`, `abs`, `min` and `max` are already exact IEEE
//! operations and need no wrapper. Use the `p`-prefixed methods for anything
//! transcendental.

use mod_api::strict_math as sm;

pub trait Portable {
    fn psin(self) -> f64;
    fn pcos(self) -> f64;
    fn pexp(self) -> f64;
    /// `self.atan2(x)`, with `self` as y.
    fn patan2(self, x: f64) -> f64;
    fn phypot(self, other: f64) -> f64;
    fn ppow(self, exponent: f64) -> f64;
}

impl Portable for f64 {
    #[inline]
    fn psin(self) -> f64 {
        sm::sin(self)
    }
    #[inline]
    fn pcos(self) -> f64 {
        sm::cos(self)
    }
    #[inline]
    fn pexp(self) -> f64 {
        sm::exp(self)
    }
    #[inline]
    fn patan2(self, x: f64) -> f64 {
        sm::atan2(self, x)
    }
    #[inline]
    fn phypot(self, other: f64) -> f64 {
        sm::hypot(self, other)
    }
    #[inline]
    fn ppow(self, exponent: f64) -> f64 {
        sm::pow(self, exponent)
    }
}
