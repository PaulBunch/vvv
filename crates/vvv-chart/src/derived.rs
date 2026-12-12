// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Mark data derived from a series rather than read point by point.

use ferrochart_core::Error;
use ferrochart_plot::MarkData;
use vvv_core::Series;
use vvv_core::histogram;

/// Bins the series' X values and returns one bar per bin.
///
/// Bin centers are scaled by `x_scale` so they stay on the plot's X axis;
/// heights are the counts. An empty series yields an empty mark.
///
/// # Errors
///
/// A [`ferrochart_core::Error`] if the bin count is outside `1..=1_000_000`.
pub fn histogram(series: &Series, bins: usize, x_scale: f64) -> Result<MarkData, Error> {
    let values: Vec<f64> = series.points().iter().map(|point| point.x).collect();
    let histogram = histogram::histogram(&values, bins)
        .ok_or(Error::InvalidArgument("bin count must be 1 to 1 000 000"))?;
    let centers = histogram
        .edges
        .windows(2)
        .map(|edges| (edges[0] + edges[1]) * 0.5 * x_scale)
        .collect();
    Ok(MarkData::xy(centers, histogram.counts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrochart_plot::compute::{self, Bins};

    #[test]
    fn core_histogram_matches_the_vendor_compute() {
        for (values, bins) in [
            (vec![1.0, 2.0, 2.5, 4.0], 3),
            (vec![0.0, 1.0, 2.0, 3.0], 2),
            (vec![2.0, 2.0, 2.0], 5),
            (Vec::new(), 20),
        ] {
            let ours = histogram::histogram(&values, bins).expect("valid bins");
            let vendor = compute::histogram(&values, Bins::Count(bins)).expect("valid bins");
            assert_eq!(ours.edges, vendor.edges, "{values:?} / {bins}");
            assert_eq!(ours.counts, vendor.counts, "{values:?} / {bins}");
        }
    }
}
