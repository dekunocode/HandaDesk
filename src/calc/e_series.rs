//! E-Series (E12 / E24 / E96) optimal standard resistor value & ratio finder.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ESeries {
    E12,
    #[default]
    E24,
    E96,
}

impl ESeries {
    pub fn label(self) -> &'static str {
        match self {
            Self::E12 => "E12",
            Self::E24 => "E24",
            Self::E96 => "E96",
        }
    }

    pub fn base_values(self) -> &'static [f64] {
        match self {
            Self::E12 => &E12_BASE,
            Self::E24 => &E24_BASE,
            Self::E96 => &E96_BASE,
        }
    }
}

pub const E12_BASE: [f64; 12] = [
    1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2,
];

pub const E24_BASE: [f64; 24] = [
    1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6,
    6.2, 6.8, 7.5, 8.2, 9.1,
];

pub const E96_BASE: [f64; 96] = [
    1.00, 1.02, 1.05, 1.07, 1.10, 1.13, 1.15, 1.18, 1.21, 1.24, 1.27, 1.30, 1.33, 1.37, 1.40, 1.43,
    1.47, 1.50, 1.54, 1.58, 1.62, 1.65, 1.69, 1.74, 1.78, 1.82, 1.87, 1.91, 1.96, 2.00, 2.05, 2.10,
    2.15, 2.21, 2.26, 2.32, 2.37, 2.43, 2.49, 2.55, 2.61, 2.67, 2.74, 2.80, 2.87, 2.94, 3.01, 3.09,
    3.16, 3.24, 3.32, 3.40, 3.48, 3.57, 3.65, 3.74, 3.83, 3.92, 4.02, 4.12, 4.22, 4.32, 4.42, 4.53,
    4.64, 4.75, 4.87, 4.99, 5.11, 5.23, 5.36, 5.49, 5.62, 5.76, 5.90, 6.04, 6.19, 6.34, 6.49, 6.65,
    6.81, 6.98, 7.15, 7.32, 7.50, 7.68, 7.87, 8.06, 8.25, 8.45, 8.66, 8.87, 9.09, 9.31, 9.53, 9.76,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchTopology {
    Single,
    Series,
    Parallel,
    RatioDivider, // R2 / (R1 + R2)
    RatioDirect,  // R2 / R1
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ESeriesCandidate {
    pub topology: MatchTopology,
    pub r1: f64,
    pub r2: Option<f64>,
    /// Effective resistance (Ω) for Single/Series/Parallel, or effective ratio for Ratio*.
    pub effective: f64,
    /// Signed percentage error `(effective - target) / target * 100`.
    pub error_pct: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RatioKind {
    /// Voltage divider ratio: `Vout / Vin = R2 / (R1 + R2)` in `(0, 1)`.
    Divider,
    /// Direct resistor ratio: `Rf / Rin = R2 / R1` in `(0, +inf)`.
    Direct,
}

/// Generates sorted standard resistor values from `10^min_exp` through `10^max_exp`.
fn generate_decade_values(series: ESeries, min_exp: i32, max_exp: i32) -> Vec<f64> {
    let base = series.base_values();
    let mut vals = Vec::with_capacity(((max_exp - min_exp + 1).max(0) as usize) * base.len());
    for exp in min_exp..=max_exp {
        let scale = 10f64.powi(exp);
        for &b in base {
            // Round slightly to avoid 4.700000000000001 artifacts
            let v = (b * 100.0).round() * (scale / 100.0);
            vals.push(v);
        }
    }
    vals
}

/// Returns the single closest standard value in `series` to `target`.
pub fn nearest_single(target: f64, series: ESeries) -> Option<(f64, f64)> {
    if !target.is_finite() || target <= 0.0 {
        return None;
    }
    let exp = target.log10().floor() as i32;
    let vals = generate_decade_values(series, exp - 1, exp + 1);
    let best = vals
        .into_iter()
        .min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs()))?;
    let err = (best - target) / target * 100.0;
    Some((best, err))
}

/// Finds the Top N single, 2-resistor series, and 2-resistor parallel standard matches for `target_ohm`.
pub fn find_best_resistance(
    target_ohm: f64,
    series: ESeries,
    top_n: usize,
) -> Result<Vec<ESeriesCandidate>, String> {
    if !target_ohm.is_finite() || target_ohm <= 0.0 {
        return Err("Target resistance must be positive".into());
    }
    let top_n = top_n.max(1);
    let exp = target_ohm.log10().floor() as i32;

    // 1. Single candidates around target decade
    let single_pool = generate_decade_values(series, exp - 1, exp + 1);
    let mut candidates: Vec<ESeriesCandidate> = Vec::with_capacity(top_n * 6);
    if let Some((best_r, best_err)) = nearest_single(target_ohm, series) {
        candidates.push(ESeriesCandidate {
            topology: MatchTopology::Single,
            r1: best_r,
            r2: None,
            effective: best_r,
            error_pct: best_err,
        });
    }
    // Also add 2nd-closest single if helpful
    let mut singles_sorted: Vec<(f64, f64)> = single_pool
        .iter()
        .map(|&r| (r, (r - target_ohm) / target_ohm * 100.0))
        .collect();
    singles_sorted.sort_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
    for &(r, err) in singles_sorted.iter().skip(1).take(2) {
        candidates.push(ESeriesCandidate {
            topology: MatchTopology::Single,
            r1: r,
            r2: None,
            effective: r,
            error_pct: err,
        });
    }

    // 2. Series pair: R1 + R2 ≈ target (both <= target, useful down to 0.01x target)
    let series_pool = generate_decade_values(series, exp - 2, exp);
    let series_pool: Vec<f64> = series_pool
        .into_iter()
        .filter(|&r| r < target_ohm * 1.05)
        .collect();

    let mut pair_hits: Vec<ESeriesCandidate> = Vec::new();
    for (i, &r1) in series_pool.iter().enumerate() {
        let need = target_ohm - r1;
        if need <= 0.0 {
            continue;
        }
        let pos = series_pool.partition_point(|&r| r < need);
        for &idx in &[pos.saturating_sub(1), pos] {
            if idx < series_pool.len() && idx >= i {
                let r2 = series_pool[idx];
                let eff = r1 + r2;
                let err = (eff - target_ohm) / target_ohm * 100.0;
                if err.abs() <= 5.0 {
                    pair_hits.push(ESeriesCandidate {
                        topology: MatchTopology::Series,
                        r1: r2.max(r1),
                        r2: Some(r2.min(r1)),
                        effective: eff,
                        error_pct: err,
                    });
                }
            }
        }
    }

    // 3. Parallel pair: (R1 * R2) / (R1 + R2) ≈ target (both > target, up to ~100x target)
    let parallel_pool = generate_decade_values(series, exp, exp + 2);
    let parallel_pool: Vec<f64> = parallel_pool
        .into_iter()
        .filter(|&r| r > target_ohm * 1.001)
        .collect();

    for (i, &r1) in parallel_pool.iter().enumerate() {
        // 1/r2 = 1/target - 1/r1 => r2 = (r1 * target) / (r1 - target)
        let denom = r1 - target_ohm;
        if denom <= 0.0 {
            continue;
        }
        let need = (r1 * target_ohm) / denom;
        let pos = parallel_pool.partition_point(|&r| r < need);
        for &idx in &[pos.saturating_sub(1), pos] {
            if idx < parallel_pool.len() && idx >= i {
                let r2 = parallel_pool[idx];
                let eff = (r1 * r2) / (r1 + r2);
                let err = (eff - target_ohm) / target_ohm * 100.0;
                if err.abs() <= 5.0 {
                    pair_hits.push(ESeriesCandidate {
                        topology: MatchTopology::Parallel,
                        r1: r1.min(r2),
                        r2: Some(r1.max(r2)),
                        effective: eff,
                        error_pct: err,
                    });
                }
            }
        }
    }

    candidates.extend(pair_hits);
    sort_and_dedup(&mut candidates, top_n);
    Ok(candidates)
}

/// Finds the Top N `(R1, R2)` resistor pairs in `series` matching `target_ratio`.
/// Practical range defaults to 1kΩ..100kΩ so recommended pairs stay well-behaved for real circuits.
pub fn find_best_ratio(
    target_ratio: f64,
    kind: RatioKind,
    series: ESeries,
    top_n: usize,
) -> Result<Vec<ESeriesCandidate>, String> {
    if !target_ratio.is_finite() || target_ratio <= 0.0 {
        return Err("Target ratio must be positive".into());
    }
    if kind == RatioKind::Divider && target_ratio >= 1.0 {
        return Err("Divider ratio (Vout/Vin) must be strictly between 0 and 1".into());
    }
    let top_n = top_n.max(1);

    // Search over 1kΩ..1MΩ (exp 3..=5, i.e., 1k..999k) so standard practical resistor values are suggested.
    let pool = generate_decade_values(series, 3, 5);
    let mut candidates: Vec<ESeriesCandidate> = Vec::new();

    for &r1 in &pool {
        let ideal_r2 = match kind {
            RatioKind::Divider => r1 * target_ratio / (1.0 - target_ratio),
            RatioKind::Direct => r1 * target_ratio,
        };
        if !ideal_r2.is_finite() || ideal_r2 <= 0.0 {
            continue;
        }
        let pos = pool.partition_point(|&r| r < ideal_r2);
        for &idx in &[pos.saturating_sub(1), pos] {
            if idx < pool.len() {
                let r2 = pool[idx];
                let (eff, topology) = match kind {
                    RatioKind::Divider => (r2 / (r1 + r2), MatchTopology::RatioDivider),
                    RatioKind::Direct => (r2 / r1, MatchTopology::RatioDirect),
                };
                let err = (eff - target_ratio) / target_ratio * 100.0;
                candidates.push(ESeriesCandidate {
                    topology,
                    r1,
                    r2: Some(r2),
                    effective: eff,
                    error_pct: err,
                });
            }
        }
    }

    // Prefer lower error, and among identical ratios (e.g. 10k/20k vs 100k/200k), prefer values near 10kΩ.
    candidates.sort_by(|a, b| {
        let ea = (a.error_pct.abs() * 1e6).round();
        let eb = (b.error_pct.abs() * 1e6).round();
        ea.total_cmp(&eb).then_with(|| {
            let da = ((a.r1 + a.r2.unwrap_or(0.0)).log10() - 4.3).abs();
            let db = ((b.r1 + b.r2.unwrap_or(0.0)).log10() - 4.3).abs();
            da.total_cmp(&db)
        })
    });

    // Deduplicate decade-scaled equivalents (same normalized mantissa pair) so Top N shows diverse pairs.
    let mut unique: Vec<ESeriesCandidate> = Vec::with_capacity(top_n);
    for cand in candidates {
        let is_dup = unique.iter().any(|u| {
            let r2_a = cand.r2.unwrap_or(1.0);
            let r2_b = u.r2.unwrap_or(1.0);
            let same_exact =
                (cand.r1 - u.r1).abs() <= u.r1 * 1e-6 && (r2_a - r2_b).abs() <= r2_b * 1e-6;
            let ratio_scale = cand.r1 / u.r1;
            let same_scaled = (r2_a / r2_b - ratio_scale).abs() <= ratio_scale * 1e-5;
            same_exact || same_scaled
        });
        if !is_dup {
            unique.push(cand);
            if unique.len() >= top_n {
                break;
            }
        }
    }
    Ok(unique)
}

fn sort_and_dedup(candidates: &mut Vec<ESeriesCandidate>, top_n: usize) {
    // Prefer smaller |error|, then Single over pairs, then smaller spread between R1 and R2.
    candidates.sort_by(|a, b| {
        let ea = (a.error_pct.abs() * 1e5).round();
        let eb = (b.error_pct.abs() * 1e5).round();
        ea.total_cmp(&eb).then_with(|| {
            let rank_a = if a.topology == MatchTopology::Single { 0 } else { 1 };
            let rank_b = if b.topology == MatchTopology::Single { 0 } else { 1 };
            rank_a.cmp(&rank_b)
        })
    });

    let mut deduped: Vec<ESeriesCandidate> = Vec::with_capacity(top_n);
    for c in candidates.drain(..) {
        let exists = deduped.iter().any(|u| {
            u.topology == c.topology
                && (u.r1 - c.r1).abs() <= c.r1.abs() * 1e-6 + 1e-12
                && match (u.r2, c.r2) {
                    (None, None) => true,
                    (Some(a), Some(b)) => (a - b).abs() <= b.abs() * 1e-6 + 1e-12,
                    _ => false,
                }
        });
        if !exists {
            deduped.push(c);
            if deduped.len() >= top_n {
                break;
            }
        }
    }
    *candidates = deduped;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_single_match_ranks_first() {
        let res = find_best_resistance(4700.0, ESeries::E24, 8).unwrap();
        assert!(!res.is_empty());
        assert_eq!(res[0].topology, MatchTopology::Single);
        assert!((res[0].r1 - 4700.0).abs() < 1e-6);
        assert!(res[0].error_pct.abs() < 1e-6);
    }

    #[test]
    fn series_or_parallel_improves_nonstandard_target() {
        // 3.75kΩ is halfway between E24 3.6k and 3.9k (~4% single error); pairs should achieve <0.2%.
        let res = find_best_resistance(3750.0, ESeries::E24, 10).unwrap();
        assert!(!res.is_empty());
        assert!(
            res[0].error_pct.abs() < 0.2,
            "Expected <0.2% error, got {}%",
            res[0].error_pct
        );
        assert_ne!(res[0].topology, MatchTopology::Single);
    }

    #[test]
    fn e96_table_has_96_sorted_values() {
        assert_eq!(E96_BASE.len(), 96);
        for w in E96_BASE.windows(2) {
            assert!(w[0] < w[1]);
        }
    }

    #[test]
    fn divider_ratio_finds_5v_to_3v3_pair() {
        let target = 3.3 / 5.0; // 0.66
        let res = find_best_ratio(target, RatioKind::Divider, ESeries::E24, 6).unwrap();
        assert!(!res.is_empty());
        assert!(
            res[0].error_pct.abs() < 0.3,
            "5V->3.3V divider error too large: {}%",
            res[0].error_pct
        );
    }

    #[test]
    fn rejects_invalid_ratio() {
        assert!(find_best_ratio(1.2, RatioKind::Divider, ESeries::E24, 5).is_err());
        assert!(find_best_ratio(-0.5, RatioKind::Direct, ESeries::E24, 5).is_err());
    }
}
