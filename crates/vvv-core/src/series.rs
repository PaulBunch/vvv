// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Series and dataset model: points, OHLC-backed series, and their bounds.

use crate::{AxisKind, KeyKind, OhlcBars, Presentation, Viewport};

/// One 2D point in domain coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Domain X coordinate.
    pub x: f64,
    /// Domain Y coordinate.
    pub y: f64,
}

/// A single loaded 2D series in domain coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    axis_kind: AxisKind,
    domain_key: KeyKind,
    categories: Vec<String>,
    pub(crate) points: Vec<Point>,
    bars: Option<OhlcBars>,
}

impl Series {
    /// Wraps points into a series with an explicit axis and domain-key type.
    #[must_use]
    pub fn new(points: Vec<Point>, axis_kind: AxisKind, domain_key: KeyKind) -> Self {
        Self {
            axis_kind,
            domain_key,
            categories: Vec::new(),
            points,
            bars: None,
        }
    }

    /// Wraps points into a categorical series with ordered category keys.
    #[must_use]
    pub fn with_categories(
        points: Vec<Point>,
        axis_kind: AxisKind,
        domain_key: KeyKind,
        categories: Vec<String>,
    ) -> Self {
        Self {
            axis_kind,
            domain_key,
            categories,
            points,
            bars: None,
        }
    }

    /// Wraps OHLC bars as a timestamp-indexed series.
    ///
    /// shortcut: points are the close projection until the columnar cache.
    #[must_use]
    pub fn with_ohlc(bars: OhlcBars) -> Self {
        let points = bars
            .time
            .iter()
            .zip(&bars.close)
            .map(|(&x, &y)| Point { x, y })
            .collect();
        Self {
            axis_kind: AxisKind::ContinuousDateTime,
            domain_key: KeyKind::Timestamp,
            categories: Vec::new(),
            points,
            bars: Some(bars),
        }
    }

    /// The role of the horizontal axis.
    #[must_use]
    pub fn axis_kind(&self) -> AxisKind {
        self.axis_kind
    }

    /// The type of the horizontal domain key.
    #[must_use]
    pub fn domain_key(&self) -> KeyKind {
        self.domain_key
    }

    /// Ordered category keys on a categorical X axis, if any.
    #[must_use]
    pub fn categories(&self) -> &[String] {
        &self.categories
    }

    /// The series points in file order.
    #[must_use]
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// The OHLC bars behind this series, when it is an OHLC series.
    #[must_use]
    pub fn bars(&self) -> Option<&OhlcBars> {
        self.bars.as_ref()
    }

    /// Whether the series carries OHLC bars.
    #[must_use]
    pub fn is_ohlc(&self) -> bool {
        self.bars.is_some()
    }

    /// Number of points.
    #[must_use]
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// Whether the series has no points.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// Domain bounds of the series, or `None` when empty.
    ///
    /// For a categorical axis the X bounds cover the full slots `[0, n]`
    /// (each category is one slot wide), not only the point centers.
    #[must_use]
    pub fn bounds(&self) -> Option<Viewport> {
        if let Some(bars) = &self.bars {
            let first = *bars.time.first()?;
            let mut bounds = Viewport {
                x_min: first,
                x_max: first,
                y_min: f64::INFINITY,
                y_max: f64::NEG_INFINITY,
            };
            for &time in &bars.time {
                bounds.x_min = bounds.x_min.min(time);
                bounds.x_max = bounds.x_max.max(time);
            }
            for (&low, &high) in bars.low.iter().zip(&bars.high) {
                bounds.y_min = bounds.y_min.min(low);
                bounds.y_max = bounds.y_max.max(high);
            }
            return (bounds.y_min <= bounds.y_max).then_some(bounds);
        }
        let mut points = self.points.iter();
        let first = points.next()?;
        let mut bounds = Viewport {
            x_min: first.x,
            x_max: first.x,
            y_min: first.y,
            y_max: first.y,
        };
        for point in points {
            bounds.x_min = bounds.x_min.min(point.x);
            bounds.x_max = bounds.x_max.max(point.x);
            bounds.y_min = bounds.y_min.min(point.y);
            bounds.y_max = bounds.y_max.max(point.y);
        }
        if self.axis_kind == AxisKind::Categorical {
            bounds.x_min = bounds.x_min.min(0.0);
            bounds.x_max = (bounds.x_max + 1.0).max(self.categories.len() as f64);
        }
        Some(bounds)
    }
}

/// One named series from a parsed table.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedSeries {
    /// Column name the series was parsed from.
    pub name: String,
    /// The parsed points.
    pub series: Series,
    /// How the series is drawn.
    pub presentation: Presentation,
}

impl NamedSeries {
    /// Wraps a series under a display name.
    #[must_use]
    pub fn new(name: impl Into<String>, series: Series) -> Self {
        Self {
            name: name.into(),
            series,
            presentation: Presentation::default(),
        }
    }
}

/// A table parsed into one or more named series that share one X axis.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dataset {
    /// Dataset display name, usually the file stem.
    pub name: String,
    /// Series in mapping order.
    pub series: Vec<NamedSeries>,
}

impl Dataset {
    /// Wraps named series under a dataset name.
    #[must_use]
    pub fn new(name: impl Into<String>, series: Vec<NamedSeries>) -> Self {
        Self {
            name: name.into(),
            series,
        }
    }

    /// Number of series.
    #[must_use]
    pub fn len(&self) -> usize {
        self.series.len()
    }

    /// Whether the dataset has no series.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.series.is_empty()
    }

    /// The first series, if any.
    #[must_use]
    pub fn first(&self) -> Option<&NamedSeries> {
        self.series.first()
    }

    /// The first series' points, if any.
    #[must_use]
    pub fn first_series(&self) -> Option<&Series> {
        self.first().map(|named| &named.series)
    }

    /// Series names in mapping order.
    pub fn series_names(&self) -> impl Iterator<Item = &str> {
        self.series.iter().map(|named| named.name.as_str())
    }

    /// Whether any series carries OHLC bars.
    #[must_use]
    pub fn has_bars(&self) -> bool {
        self.series.iter().any(|named| named.series.is_ohlc())
    }

    /// Total points across all series.
    #[must_use]
    pub fn point_count(&self) -> usize {
        self.series.iter().map(|named| named.series.len()).sum()
    }

    /// Union of the series bounds, or `None` when every series is empty.
    #[must_use]
    pub fn bounds(&self) -> Option<Viewport> {
        self.series
            .iter()
            .filter_map(|named| named.series.bounds())
            .reduce(|a, b| Viewport {
                x_min: a.x_min.min(b.x_min),
                x_max: a.x_max.max(b.x_max),
                y_min: a.y_min.min(b.y_min),
                y_max: a.y_max.max(b.y_max),
            })
    }
}
