// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! First-party `Plot` view: one plot, one mark and the dataset revision.
//!
//! [`PlotView::set_data`] rebuilds mark columns only when the caller reports a
//! new dataset revision. Viewport changes only move the plot view, so repeated
//! redraws on pan/zoom do not allocate new `MarkData`.

use ferrochart_core::Error;
use ferrochart_core::geom::SizeCss;
use ferrochart_plot::PlotOptions;
use ferrochart_plot::{AxisId, AxisOptions, MarkData, MarkId, MarkKind, MarkOptions, Plot};
use vvv_core::{AxisKind, KeyKind, Series, Viewport};

/// A `Plot` reused across frames with data rebuilt only on a new dataset.
#[derive(Debug)]
pub struct PlotView {
    plot: Plot,
    mark: Option<MarkId>,
    data_revision: Option<u64>,
    view: Option<Viewport>,
    /// Core timestamps are Unix seconds; `Plot` date axes expect UTC ms.
    x_scale: f64,
}

impl Default for PlotView {
    fn default() -> Self {
        Self::new()
    }
}

impl PlotView {
    /// An empty plot with the default theme and axes.
    #[must_use]
    pub fn new() -> Self {
        Self {
            plot: Plot::new(PlotOptions::default()),
            mark: None,
            data_revision: None,
            view: None,
            x_scale: 1.0,
        }
    }

    /// The plot itself, for reads such as `view` and `axis`.
    #[must_use]
    pub fn plot(&self) -> &Plot {
        &self.plot
    }

    /// Revision of the installed dataset, if any.
    #[must_use]
    pub fn data_revision(&self) -> Option<u64> {
        self.data_revision
    }

    /// Installs `series` when `revision` differs from the installed one.
    ///
    /// Returns whether the mark data was rebuilt.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the plot rejects the axis or the data.
    pub fn set_data(&mut self, series: &Series, revision: u64) -> Result<bool, Error> {
        if self.data_revision == Some(revision) {
            return Ok(false);
        }

        self.plot.set_axis(AxisId::X, axis_options(series))?;
        self.x_scale = if series.domain_key() == KeyKind::Timestamp {
            1000.0
        } else {
            1.0
        };
        let x = series
            .points()
            .iter()
            .map(|point| point.x * self.x_scale)
            .collect();
        let y = series.points().iter().map(|point| point.y).collect();
        let id = match self.mark {
            Some(id) => id,
            None => {
                let id = self.plot.add_mark(MarkKind::Line, MarkOptions::default())?;
                self.mark = Some(id);
                id
            }
        };
        self.plot.set_data(id, MarkData::xy(x, y))?;
        self.data_revision = Some(revision);
        // The axis reset above dropped the explicit view.
        self.view = None;
        Ok(true)
    }

    /// Shows `viewport`; no-op when the viewport is unchanged.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the viewport is not finite and increasing.
    pub fn set_view(&mut self, viewport: Viewport) -> Result<(), Error> {
        if self.view == Some(viewport) {
            return Ok(());
        }
        self.plot.set_view(
            AxisId::X,
            viewport.x_min * self.x_scale,
            viewport.x_max * self.x_scale,
        )?;
        self.plot
            .set_view(AxisId::Right, viewport.y_min, viewport.y_max)?;
        self.view = Some(viewport);
        Ok(())
    }

    /// Removes the mark and restores default axes, keeping the `Plot` itself.
    pub fn clear(&mut self) {
        if let Some(id) = self.mark.take() {
            let _ = self.plot.remove_mark(id);
        }
        if self.data_revision.take().is_some() {
            let _ = self.plot.set_axis(AxisId::X, AxisOptions::default());
            self.x_scale = 1.0;
        }
        self.view = None;
    }

    /// Resizes the plot; CSS pixels equal physical pixels (device ratio 1).
    pub fn resize(&mut self, width: u32, height: u32) {
        self.plot.resize(
            SizeCss {
                w: width as f32,
                h: height as f32,
            },
            1.0,
        );
    }

    pub(crate) fn plot_mut(&mut self) -> &mut Plot {
        &mut self.plot
    }
}

fn axis_options(series: &Series) -> AxisOptions {
    match (series.axis_kind(), series.domain_key()) {
        (_, KeyKind::Timestamp) => AxisOptions::date(),
        (AxisKind::Categorical, _) => AxisOptions::category(),
        _ => AxisOptions::linear(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrochart_plot::AxisFormat;
    use vvv_core::Point;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn numeric_series() -> Series {
        let points = (0..64)
            .map(|i| Point {
                x: i as f64,
                y: (i as f64 * 0.2).sin(),
            })
            .collect();
        Series::new(points, AxisKind::ContinuousNumeric, KeyKind::Number)
    }

    fn full() -> Viewport {
        Viewport {
            x_min: 0.0,
            x_max: 63.0,
            y_min: -1.1,
            y_max: 1.1,
        }
    }

    #[test]
    fn installs_data_once_per_revision() -> TestResult {
        let series = numeric_series();
        let mut view = PlotView::new();

        assert!(view.set_data(&series, 1)?);
        assert!(!view.set_data(&series, 1)?);

        for viewport in [
            full(),
            Viewport {
                x_min: 10.0,
                x_max: 20.0,
                ..full()
            },
        ] {
            view.set_view(viewport)?;
            assert!(!view.set_data(&series, 1)?);
        }
        assert!(view.set_data(&series, 2)?);
        Ok(())
    }

    #[test]
    fn viewport_change_moves_the_visible_range() -> TestResult {
        let series = numeric_series();
        let mut view = PlotView::new();
        view.set_data(&series, 1)?;

        view.set_view(full())?;
        assert_eq!(view.plot().view(AxisId::X), (0.0, 63.0));

        view.set_view(Viewport {
            x_min: 10.0,
            x_max: 20.0,
            ..full()
        })?;
        assert_eq!(view.plot().view(AxisId::X), (10.0, 20.0));
        Ok(())
    }

    #[test]
    fn timestamp_axis_uses_date_format_and_milliseconds() -> TestResult {
        let seconds = 1_704_153_600.0;
        let series = Series::new(
            vec![
                Point { x: seconds, y: 1.0 },
                Point {
                    x: seconds + 86_400.0,
                    y: 2.0,
                },
            ],
            AxisKind::ContinuousDateTime,
            KeyKind::Timestamp,
        );
        let mut view = PlotView::new();
        view.set_data(&series, 1)?;

        assert_eq!(
            view.plot().axis(AxisId::X).format,
            AxisFormat::Date { utc_offset_min: 0 }
        );

        view.set_view(Viewport {
            x_min: seconds,
            x_max: seconds + 86_400.0,
            y_min: 0.0,
            y_max: 3.0,
        })?;
        assert_eq!(
            view.plot().view(AxisId::X),
            (seconds * 1000.0, (seconds + 86_400.0) * 1000.0)
        );
        Ok(())
    }
}
