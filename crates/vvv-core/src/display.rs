// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Bounds of the visible series as actually drawn.
//!
//! [`Dataset::bounds`](crate::Dataset::bounds) describes the raw data;
//! [`Dataset::display_bounds`] adds the presentation: bars and areas include
//! their base, histograms use bin counts, and stacked marks use running sums.

use crate::histogram;
use crate::{Dataset, MarkKind, Viewport, YAxis};

/// How a mark contributes to the value extent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// Line and scatter: the raw values only.
    Point,
    /// Bars and histograms: values plus the base, positive/negative stacked apart.
    Bars,
    /// Areas: values plus the base, all values stacked together.
    Area,
}

impl Class {
    fn of(kind: MarkKind) -> Self {
        match kind {
            MarkKind::Line | MarkKind::Scatter => Self::Point,
            MarkKind::Bars | MarkKind::Histogram => Self::Bars,
            MarkKind::Area => Self::Area,
        }
    }
}

struct Entry<'a> {
    values: Vec<f64>,
    base: Option<f64>,
    class: Class,
    stack: Option<&'a str>,
}

impl Dataset {
    /// Bounds of the visible series as drawn, or `None` without visible data.
    ///
    /// This is the range `fit` uses: bars and areas grow from their base,
    /// a histogram plots bin counts on Y, and stacked bars/areas use the
    /// running sums the renderer draws. Both value axes are merged.
    #[must_use]
    pub fn display_bounds(&self) -> Option<Viewport> {
        let (x_min, x_max) = self.display_x_bounds()?;
        let (y_min, y_max) = merge(
            self.display_y_bounds(YAxis::Left),
            self.display_y_bounds(YAxis::Right),
        )?;
        Some(Viewport {
            x_min,
            x_max,
            y_min,
            y_max,
        })
    }

    /// X extent of the visible series as drawn, or `None` without visible data.
    #[must_use]
    pub fn display_x_bounds(&self) -> Option<(f64, f64)> {
        let mut x = None;
        for named in self
            .series
            .iter()
            .filter(|named| named.presentation.visible)
        {
            if let Some(bounds) = named.series.bounds() {
                x = merge(x, Some((bounds.x_min, bounds.x_max)));
            }
        }
        x
    }

    /// Y extent of the visible series assigned to `axis`, as drawn.
    #[must_use]
    pub fn display_y_bounds(&self, axis: YAxis) -> Option<(f64, f64)> {
        let mut entries = Vec::new();
        for named in self
            .series
            .iter()
            .filter(|named| named.presentation.visible && named.presentation.y_axis == axis)
        {
            let class = Class::of(named.presentation.mark);
            let values = match named.presentation.mark {
                MarkKind::Histogram => {
                    let xs: Vec<f64> = named.series.points().iter().map(|point| point.x).collect();
                    histogram::histogram(&xs, named.presentation.bins)
                        .map_or_else(Vec::new, |histogram| histogram.counts)
                }
                _ => named.series.points().iter().map(|point| point.y).collect(),
            };
            entries.push(Entry {
                values,
                base: (class != Class::Point).then_some(named.presentation.base),
                class,
                stack: named
                    .presentation
                    .stack
                    .as_deref()
                    .filter(|_| class != Class::Point),
            });
        }
        y_extent(&entries)
    }
}

/// Y extent of the non-stacked entries plus every stack group.
fn y_extent(entries: &[Entry<'_>]) -> Option<(f64, f64)> {
    let mut y: Option<(f64, f64)> = None;
    for entry in entries.iter().filter(|entry| entry.stack.is_none()) {
        let mut extent = finite_extent(&entry.values);
        match entry.class {
            Class::Point => {}
            Class::Area if !entry.values.is_empty() => {
                extent = merge(extent, entry.base.map(|base| (base, base)));
            }
            Class::Bars if extent.is_some() => {
                extent = merge(extent, entry.base.map(|base| (base, base)));
            }
            Class::Area | Class::Bars => {}
        }
        y = merge(y, extent);
    }

    let mut groups: Vec<(Class, &str, Vec<usize>)> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let Some(stack) = entry.stack else {
            continue;
        };
        match groups
            .iter_mut()
            .find(|(class, name, _)| *class == entry.class && *name == stack)
        {
            Some((_, _, members)) => members.push(index),
            None => groups.push((entry.class, stack, vec![index])),
        }
    }
    for (class, _, members) in groups {
        y = merge(y, Some(stack_extent(entries, &members, class)));
    }
    y
}

/// Running-sum extent of one stack group, including zero like the renderer.
fn stack_extent(entries: &[Entry<'_>], members: &[usize], class: Class) -> (f64, f64) {
    let mut positive: Vec<f64> = Vec::new();
    let mut negative: Vec<f64> = Vec::new();
    let (mut lo, mut hi) = (0.0_f64, 0.0_f64);
    for &index in members {
        let values = &entries[index].values;
        if positive.len() < values.len() {
            positive.resize(values.len(), 0.0);
            negative.resize(values.len(), 0.0);
        }
        for (i, &value) in values.iter().enumerate() {
            if !value.is_finite() {
                continue;
            }
            if value >= 0.0 || class == Class::Area {
                positive[i] += value;
                hi = hi.max(positive[i]);
                lo = lo.min(positive[i]);
            } else {
                negative[i] += value;
                lo = lo.min(negative[i]);
            }
        }
    }
    (lo, hi)
}

fn finite_extent(values: &[f64]) -> Option<(f64, f64)> {
    values
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .fold(None, |extent, value| {
            Some(match extent {
                Some((lo, hi)) => (lo.min(value), hi.max(value)),
                None => (value, value),
            })
        })
}

fn merge(a: Option<(f64, f64)>, b: Option<(f64, f64)>) -> Option<(f64, f64)> {
    match (a, b) {
        (Some((a_lo, a_hi)), Some((b_lo, b_hi))) => Some((a_lo.min(b_lo), a_hi.max(b_hi))),
        (Some(extent), None) | (None, Some(extent)) => Some(extent),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AxisKind, KeyKind, NamedSeries, Point, Series};

    fn series(ys: &[f64]) -> Series {
        Series::new(
            ys.iter()
                .enumerate()
                .map(|(index, &y)| Point { x: index as f64, y })
                .collect(),
            AxisKind::ContinuousNumeric,
            KeyKind::Number,
        )
    }

    fn dataset(named: Vec<NamedSeries>) -> Dataset {
        Dataset::new("test", named)
    }

    fn test_bars(name: &str, ys: &[f64], stack: Option<&str>) -> NamedSeries {
        let mut named = NamedSeries::new(name, series(ys));
        named.presentation.mark = MarkKind::Bars;
        named.presentation.stack = stack.map(str::to_string);
        named
    }

    #[test]
    fn line_bounds_ignore_presentation_extras() {
        let bounds = dataset(vec![NamedSeries::new("a", series(&[10.0, 20.0]))])
            .display_bounds()
            .expect("bounds");
        assert_eq!((bounds.y_min, bounds.y_max), (10.0, 20.0));
    }

    #[test]
    fn bars_and_areas_include_their_base() {
        let mut bars = NamedSeries::new("bars", series(&[10.0, 20.0]));
        bars.presentation.mark = MarkKind::Bars;
        bars.presentation.base = 100.0;
        let bars = dataset(vec![bars]).display_bounds().expect("bounds");
        assert_eq!((bars.y_min, bars.y_max), (10.0, 100.0));

        let mut area = NamedSeries::new("area", series(&[10.0, 20.0]));
        area.presentation.mark = MarkKind::Area;
        area.presentation.base = -5.0;
        let area = dataset(vec![area]).display_bounds().expect("bounds");
        assert_eq!((area.y_min, area.y_max), (-5.0, 20.0));
    }

    #[test]
    fn stacked_bars_use_running_sums() {
        let bounds = dataset(vec![
            test_bars("a", &[10.0, 20.0], Some("total")),
            test_bars("b", &[5.0, 15.0], Some("total")),
        ])
        .display_bounds()
        .expect("bounds");
        assert_eq!((bounds.y_min, bounds.y_max), (0.0, 35.0));
    }

    #[test]
    fn histogram_plots_bin_counts() {
        let points = vec![
            Point { x: 0.0, y: 10.0 },
            Point { x: 1.0, y: 20.0 },
            Point { x: 2.0, y: 30.0 },
            Point { x: 3.0, y: 40.0 },
        ];
        let mut named = NamedSeries::new(
            "a",
            Series::new(points, AxisKind::ContinuousNumeric, KeyKind::Number),
        );
        named.presentation.mark = MarkKind::Histogram;
        named.presentation.bins = 2;
        let bounds = dataset(vec![named]).display_bounds().expect("bounds");
        assert_eq!((bounds.y_min, bounds.y_max), (0.0, 2.0));
        assert_eq!((bounds.x_min, bounds.x_max), (0.0, 3.0));
    }

    #[test]
    fn hidden_series_do_not_widen_the_fit() {
        let mut hidden = NamedSeries::new("hidden", series(&[-1000.0, 1000.0]));
        hidden.presentation.visible = false;
        let bounds = dataset(vec![NamedSeries::new("shown", series(&[1.0, 2.0])), hidden])
            .display_bounds()
            .expect("bounds");
        assert_eq!((bounds.y_min, bounds.y_max), (1.0, 2.0));
    }

    #[test]
    fn no_visible_series_has_no_bounds() {
        assert!(dataset(Vec::new()).display_bounds().is_none());
        let mut hidden = NamedSeries::new("hidden", series(&[1.0]));
        hidden.presentation.visible = false;
        assert!(dataset(vec![hidden]).display_bounds().is_none());
    }
}
