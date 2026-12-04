//! `StrictMath.log10`.
//!
//! Ported from `fdlibm/e_log10.c` (FDLIBM 5.3, Sun Microsystems), which is what
//! `java.lang.StrictMath.log10` is specified to be, on [`crate::strict_log`] as its
//! `__ieee754_log`. Same source family and same licence as [`crate::strict_math::exp`]
//! (decision 0025):
//!
//! ```text
//! Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
//!
//! Developed at SunPro, a Sun Microsystems, Inc. business.
//! Permission to use, copy, modify, and distribute this
//! software is freely granted, provided that this notice
//! is preserved.
//! ```
//!
//! # The algorithm, as FDLIBM states it
//!
//! ```text
//! Let log10_2hi = leading 40 bits of log10(2) and log10_2lo = log10(2) - log10_2hi,
//!     ivln10 = 1/log(10) rounded.
//! Then  n = ilogb(x), if n < 0 then n = n+1; x = scalbn(x,-n);
//!       log10(x) := n*log10_2hi + (n*log10_2lo + ivln10*log(x))
//! log10(10**N) = N for N = 0, ..., 22.
//! ```
//!
//! The order of the floating-point operations is the C's, as in [`crate::strict_exp`].

/// `two54`, `43500000 00000000`.
const TWO54: f64 = f64::from_bits(0x4350_0000_0000_0000);
/// `ivln10`, `3FDBCB7B 1526E50E`.
const IVLN10: f64 = f64::from_bits(0x3FDB_CB7B_1526_E50E);
/// `log10_2hi`, `3FD34413 509F6000`.
const LOG10_2HI: f64 = f64::from_bits(0x3FD3_4413_509F_6000);
/// `log10_2lo`, `3D59FEF3 11F12B36`.
const LOG10_2LO: f64 = f64::from_bits(0x3D59_FEF3_11F1_2B36);

/// `__ieee754_log10(x)`.
pub fn log10(x: f64) -> f64 {
    let mut x = x;
    let mut hx = (x.to_bits() >> 32) as i32;
    let lx = x.to_bits() as u32;
    let mut k: i32 = 0;
    if hx < 0x0010_0000 {
        // x < 2**-1022
        if ((hx & 0x7fff_ffff) as u32 | lx) == 0 {
            return f64::NEG_INFINITY; // log(+-0) = -inf
        }
        if hx < 0 {
            return f64::NAN; // log(-#) = NaN
        }
        // Subnormal: scale up.
        k -= 54;
        x *= TWO54;
        hx = (x.to_bits() >> 32) as i32;
    }
    if hx >= 0x7ff0_0000 {
        return x + x;
    }
    k += (hx >> 20) - 1023;
    let i = ((k as u32) & 0x8000_0000) >> 31;
    hx = (hx & 0x000f_ffff) | ((0x3ff - i as i32) << 20);
    let y = f64::from(k + i as i32);
    let x = f64::from_bits((u64::from(hx as u32) << 32) | (x.to_bits() & 0xffff_ffff));
    let z = y * LOG10_2LO + IVLN10 * crate::strict_log::log(x);
    z + y * LOG10_2HI
}

#[cfg(test)]
mod tests {
    use super::log10;

    #[test]
    fn powers_of_ten_are_exact() {
        let mut p = 1.0f64;
        for n in 0..=22 {
            assert_eq!(log10(p), f64::from(n), "10^{n}");
            p *= 10.0;
        }
    }

    #[test]
    fn specials() {
        assert_eq!(log10(0.0), f64::NEG_INFINITY);
        assert_eq!(log10(-0.0), f64::NEG_INFINITY);
        assert!(log10(-1.0).is_nan());
        assert!(log10(f64::NAN).is_nan());
        assert_eq!(log10(f64::INFINITY), f64::INFINITY);
    }
}
