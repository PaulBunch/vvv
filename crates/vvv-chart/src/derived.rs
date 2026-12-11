// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Mark data derived from a series rather than read point by point.

use ferrochart_core::Error;
use ferrochart_plot::MarkData;
use ferrochart_plot::compute::{self, Bins};
use vvv_core::Series;

/// Bins the series' X values and returns one bar per bin.
///
/// Bin centers are scaled by `x_scale` so they stay on the plot's X axis;
/// heights are the counts. An empty series yields an empty mark.
///
/// # Errors
///
/// A [`ferrochart_core::Error`] if the vendor rejects the bin count.
pub fn histogram(series: &Series, bins: usize, x_scale: f64) -> Result<MarkData, Error> {
    let values: Vec<f64> = series.points().iter().map(|point| point.x).collect();
    let histogram = compute::histogram(&values, Bins::Count(bins))?;
    let centers = histogram
        .edges
        .windows(2)
        .map(|edges| (edges[0] + edges[1]) * 0.5 * x_scale)
        .collect();
    Ok(MarkData::xy(centers, histogram.counts))
}
