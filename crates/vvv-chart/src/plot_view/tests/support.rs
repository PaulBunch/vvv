// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Shared fixtures for the `PlotView` tests.

use vvv_core::{AxisKind, Dataset, KeyKind, NamedSeries, Point, Series, Viewport};

pub(super) type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(super) fn dataset(series: &Series) -> Dataset {
    Dataset::new("test", vec![NamedSeries::new("y", series.clone())])
}

pub(super) fn numeric_series() -> Series {
    let points = (0..64)
        .map(|i| Point {
            x: i as f64,
            y: (i as f64 * 0.2).sin(),
        })
        .collect();
    Series::new(points, AxisKind::ContinuousNumeric, KeyKind::Number)
}

pub(super) fn constant_series(value: f64) -> Series {
    Series::new(
        vec![
            Point { x: 0.0, y: value },
            Point { x: 1.0, y: value },
            Point { x: 2.0, y: value },
        ],
        AxisKind::ContinuousNumeric,
        KeyKind::Number,
    )
}

pub(super) fn full() -> Viewport {
    Viewport {
        x_min: 0.0,
        x_max: 63.0,
        y_min: -1.1,
        y_max: 1.1,
    }
}
