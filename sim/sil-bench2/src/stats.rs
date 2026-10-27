//! Per-seed summaries: mean, sample SD, and Student-t 95% confidence intervals (df = n − 1).

/// Two-sided 95% Student-t critical values t_{0.975, df} for df = 1..=30.
const T975: [f64; 30] = [
    12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.160,
    2.145, 2.131, 2.120, 2.110, 2.101, 2.093, 2.086, 2.080, 2.074, 2.069, 2.064, 2.060, 2.056,
    2.052, 2.048, 2.045, 2.042,
];

/// t_{0.975, df}. Beyond 30 the value of the largest tabulated df not above `df` is used
/// (40: 2.021, 60: 2.000, 120: 1.980, ∞: 1.960), which is conservative.
pub fn t975(df: usize) -> f64 {
    match df {
        0 => f64::NAN,
        1..=30 => T975[df - 1],
        31..=39 => T975[29],
        40..=59 => 2.021,
        60..=119 => 2.000,
        120..=999 => 1.980,
        _ => 1.960,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Summary {
    pub n: usize,
    pub mean: f64,
    pub sd: f64,
    /// Half-width of the 95% t interval (NaN for n < 2).
    pub half: f64,
}

/// Mean, SD and 95% t-CI over the **defined** (non-NaN) values: a seed on which a ratio has no
/// denominator (e.g. a recall with no true detection) is left out, and `n` says how many remain.
pub fn summarize(xs: &[f64]) -> Summary {
    let v: Vec<f64> = xs.iter().copied().filter(|x| !x.is_nan()).collect();
    let xs = &v[..];
    let n = xs.len();
    if n == 0 {
        return Summary {
            n,
            mean: f64::NAN,
            sd: f64::NAN,
            half: f64::NAN,
        };
    }
    let mean = xs.iter().sum::<f64>() / n as f64;
    if n < 2 {
        return Summary {
            n,
            mean,
            sd: f64::NAN,
            half: f64::NAN,
        };
    }
    let var = xs.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1) as f64;
    let sd = var.sqrt();
    Summary {
        n,
        mean,
        sd,
        half: t975(n - 1) * sd / (n as f64).sqrt(),
    }
}

/// Paired difference a − b (same seeds, same order); a pair with a NaN side is dropped.
pub fn paired(a: &[f64], b: &[f64]) -> Summary {
    let d: Vec<f64> = a.iter().zip(b).map(|(x, y)| x - y).collect();
    summarize(&d)
}

impl Summary {
    /// "mean [lo, hi]" with `dp` decimals.
    pub fn fmt(&self, dp: usize) -> String {
        if self.half.is_nan() {
            format!("{:.*}", dp, self.mean)
        } else {
            format!(
                "{:.*} [{:.*},{:.*}]",
                dp,
                self.mean,
                dp,
                self.mean - self.half,
                dp,
                self.mean + self.half
            )
        }
    }
    /// True when the 95% CI excludes zero.
    pub fn excludes_zero(&self) -> bool {
        !self.half.is_nan() && (self.mean - self.half > 0.0 || self.mean + self.half < 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_table_and_ci() {
        assert_eq!(t975(2), 4.303);
        assert_eq!(t975(29), 2.045);
        let s = summarize(&[1.0, 2.0, 3.0]);
        assert!((s.mean - 2.0).abs() < 1e-12);
        assert!((s.sd - 1.0).abs() < 1e-12);
        assert!((s.half - 4.303 / 3f64.sqrt()).abs() < 1e-9);
        let s = summarize(&[1.0, f64::NAN, 3.0]);
        assert_eq!(s.n, 2);
        assert!((s.mean - 2.0).abs() < 1e-12);
    }
}
