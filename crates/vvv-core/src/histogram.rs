// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Equal-width histograms over finite values.
//!
//! The algorithm matches the vendored `ferrochart_plot::compute::histogram`
//! for `Bins::Count`, so derived marks and display bounds use the same bins.

/// Most bins a histogram may have.
const MAX_BINS: usize = 1_000_000;

/// Bin edges and counts; bin `k` is `[edges[k], edges[k + 1])`, the last one
/// closed on both sides.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Histogram {
    /// `counts.len() + 1` ascending edges (empty without values).
    pub edges: Vec<f64>,
    /// Number of values in each bin.
    pub counts: Vec<f64>,
}

/// Counts the finite `values` in `bins` equal intervals.
///
/// A constant range is widened by `0.5` on each side, matching numpy and the
/// vendored plot. Returns `None` for a bin count outside `1..=1_000_000`.
#[must_use]
pub fn histogram(values: &[f64], bins: usize) -> Option<Histogram> {
    if bins == 0 || bins > MAX_BINS {
        return None;
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &value in values {
        if value.is_finite() {
            lo = lo.min(value);
            hi = hi.max(value);
        }
    }
    if !lo.is_finite() {
        return Some(Histogram::default());
    }
    let spread = hi > lo;
    let (e0, step) = if spread {
        (lo, (hi - lo) / bins as f64)
    } else {
        (lo - 0.5, 1.0 / bins as f64)
    };
    let edges = (0..=bins)
        .map(|k| {
            if k == bins {
                if spread { hi } else { hi + 0.5 }
            } else {
                e0 + step * k as f64
            }
        })
        .collect::<Vec<_>>();
    let mut counts = vec![0.0; bins];
    for &value in values {
        if !value.is_finite() {
            continue;
        }
        let mut k = (((value - e0) / step).floor().max(0.0) as usize).min(bins - 1);
        // Rounding near an edge: settle on the bin whose edges hold the value.
        if value < edges[k] && k > 0 {
            k -= 1;
        } else if k + 1 < bins && value >= edges[k + 1] {
            k += 1;
        }
        counts[k] += 1.0;
    }
    Some(Histogram { edges, counts })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_vendor_definition() {
        let histogram = histogram(&[1.0, 2.0, 2.5, 4.0], 3).expect("valid bins");
        assert_eq!(histogram.edges, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(histogram.counts, [1.0, 2.0, 1.0]);
    }

    #[test]
    fn a_constant_range_is_widened() {
        let histogram = histogram(&[2.0, 2.0], 4).expect("valid bins");
        assert_eq!(histogram.edges, [1.5, 1.75, 2.0, 2.25, 2.5]);
        assert_eq!(histogram.counts, [0.0, 0.0, 2.0, 0.0]);
    }

    #[test]
    fn empty_and_non_finite_values_have_no_bins() {
        assert_eq!(histogram(&[], 10), Some(Histogram::default()));
        assert_eq!(
            histogram(&[f64::NAN, f64::INFINITY], 10),
            Some(Histogram::default())
        );
    }

    #[test]
    fn rejects_an_invalid_bin_count() {
        assert_eq!(histogram(&[1.0], 0), None);
        assert_eq!(histogram(&[1.0], 1_000_001), None);
    }
}
