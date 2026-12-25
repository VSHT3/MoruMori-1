//! The logarithm and the exponential, which `std` takes from a C library and
//! the PSP has none. Both split off the power of two and sum a short series
//! for the rest, at most one unit in the last place from the true value.

/// ln 2 in two parts. The first has 42 bits: times any exponent it is exact.
const LN2: f64 = 0.6931471805598903;
const LN2_REST: f64 = 5.497923018708371e-14;

/// a[0] x + a[1] x^2 + a[2] x^3 ...
fn series(x: f64, a: &[f64]) -> f64 {
    a.iter().rev().fold(0.0, |sum, a| x * (a + sum))
}

/// 2^n, for n from -1022 to 1023.
fn power_of_two(n: i32) -> f64 {
    f64::from_bits(((n + 1023) as u64) << 52)
}

/// x = 2^k (1 + f), with 1 + f between the roots of 1/2 and 2. The series is
/// that of the area tangent, for s = f / (2 + f):
/// ln(1 + f) = 2 (s + s^3/3 + s^5/5 + ...). Because 2s = f - s f, this is f
/// less a small term, and f is exact.
pub fn log(x: f64) -> f64 {
    const ODD: [f64; 10] =
        [1.0 / 3.0, 1.0 / 5.0, 1.0 / 7.0, 1.0 / 9.0, 1.0 / 11.0, 1.0 / 13.0, 1.0 / 15.0, 1.0 / 17.0, 1.0 / 19.0, 1.0 / 21.0];
    if x.is_nan() || x <= 0.0 {
        return if x == 0.0 { f64::NEG_INFINITY } else { f64::NAN };
    }
    if x == f64::INFINITY {
        return x;
    }
    let (x, below) = if x < f64::MIN_POSITIVE { (x * power_of_two(54), 54) } else { (x, 0) };
    let mut k = (x.to_bits() >> 52) as i32 - 1023;
    let mut m = x / power_of_two(k);
    if m > std::f64::consts::SQRT_2 {
        m *= 0.5;
        k += 1;
    }
    let (f, k) = (m - 1.0, (k - below) as f64);
    let s = f / (2.0 + f);
    let less = s * (f - 2.0 * series(s * s, &ODD));
    // What the sum of the two large parts loses is added with the small ones.
    let sum = k * LN2 + f;
    let lost = f - (sum - k * LN2);
    sum + (lost - (less - k * LN2_REST))
}

/// x = k ln 2 + r, with r at most half of ln 2, and
/// e^r = 1 + r + r^2 (1/2! + r/3! + r^2/4! + ...).
pub fn exp(x: f64) -> f64 {
    /// 1/3! to 1/14!.
    const FACTORIALS: [f64; 12] = {
        let (mut a, mut product, mut n) = ([0.0; 12], 2.0, 0);
        while n < 12 {
            product *= (n + 3) as f64;
            a[n] = 1.0 / product;
            n += 1;
        }
        a
    };
    if x.is_nan() {
        return x;
    }
    if x > 709.782712893384 {
        return f64::INFINITY;
    }
    if x < -745.1332191019412 {
        return 0.0;
    }
    let k = (x / std::f64::consts::LN_2 + if x < 0.0 { -0.5 } else { 0.5 }) as i32;
    let (large, small) = (x - k as f64 * LN2, k as f64 * LN2_REST);
    let r = large - small;
    let lost = (large - r) - small;
    let more = r * r * (0.5 + series(r, &FACTORIALS)) + lost;
    let sum = 1.0 + r;
    let sum = sum + (r - (sum - 1.0) + more);
    // In two steps: 2^k alone may be too large or too small for a number.
    sum * power_of_two(k / 2) * power_of_two(k - k / 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::*;

    /// Numbers that can be told apart between the two.
    fn apart(a: f64, b: f64) -> u64 {
        let place = |x: f64| if x < 0.0 { -((x.to_bits() << 1 >> 1) as i64) } else { x.to_bits() as i64 };
        if a.is_nan() && b.is_nan() { 0 } else { place(a).abs_diff(place(b)) }
    }

    /// A million values each, against the C library of this computer.
    #[test]
    fn as_near_as_can_be() {
        let mut seed = 1u64;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for i in 0..1_000_000 {
            let bits = random();
            let share = bits as f64 / u64::MAX as f64;
            // Any number there is, one near 1, and what a search asks for.
            let x = [f64::from_bits(bits % f64::INFINITY.to_bits()), 0.5 + share, 100.0 * share][i % 3];
            assert!(apart(log(x), x.ln()) <= 1, "ln {x:e}: {:e}, not {:e}", log(x), x.ln());
            let x = [1455.0 * share - 745.2, share - 0.5, 40.0 * share - 20.0][i % 3];
            assert!(apart(exp(x), x.exp()) <= 1, "exp {x:e}: {:e}, not {:e}", exp(x), x.exp());
        }
        for x in [0.0, -0.0, -1.0, 1.0, 2.0, 5e-324, f64::MIN_POSITIVE, f64::MAX, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 709.79, -745.2, -745.1] {
            assert!(apart(log(x), x.ln()) <= 1 && apart(exp(x), x.exp()) <= 1, "{x}");
        }
        assert!(log(1.0) == 0.0 && exp(0.0) == 1.0);
    }

    /// The numbers the search makes of them (src/search.rs) are the same:
    /// `init_tables`, `chances` and the time a move is given.
    #[test]
    fn same_in_the_search() {
        for (base, div) in [(eff_noisy_base(), eff_noisy_div()), (eff_quiet_base(), eff_quiet_div())] {
            let spare = |ln: fn(f64) -> f64, d: i32, m: i32| {
                ((base as f64 / 100.0 + ln(d as f64) * ln(m as f64) * 100.0 / div as f64) * 1024.0) as i32
            };
            for (d, m) in (1..64).flat_map(|d| (1..64).map(move |m| (d, m))) {
                assert_eq!(spare(log, d, m), spare(f64::ln, d, m), "depth {d}, move {m}");
            }
        }
        for score in -32_000..=32_000 {
            for men in 2..=32 {
                let full = men as f64 / 32.0;
                let (half, width) = (152.0 - 74.3 * full, 25.5 - 3.4 * full);
                let above = |exp: fn(f64) -> f64| (1000.0 / (1.0 + exp((half - score as f64) / width))).round() as i32;
                assert_eq!(above(exp), above(f64::exp), "score {score}, {men} men");
            }
            let now = |exp: fn(f64) -> f64| 1000.0 / (1.0 + exp(-score as f64 / 85.0));
            assert!((now(exp) - now(f64::exp)).abs() < 1e-12, "score {score}");
        }
    }
}
