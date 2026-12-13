// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Dataset installation: core series become plot marks on a new dataset or
//! presentation revision.

use ferrochart_core::Error;
use ferrochart_plot::{AxisId, MarkKind as PlotMarkKind};
use vvv_core::{ChartStyle, Dataset, KeyKind, YAxis};

use super::PlotView;
use super::adapters::{
    axis_options, log_axis, mark_data, mark_options, plot_mark_kind, stack_ids, uses_axis,
    validate_log_axis, y_axis_options,
};

impl PlotView {
    /// Installs `dataset` when `revision` differs from the installed one.
    ///
    /// Thin wrapper over [`set_data_styled`](Self::set_data_styled) for callers
    /// without presentation state: it uses presentation revision `0` and the
    /// default [`ChartStyle`].
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the plot rejects the axis or the data,
    /// or if a series requests a log axis with non-positive values.
    pub fn set_data(&mut self, dataset: &Dataset, revision: u64) -> Result<bool, Error> {
        self.set_data_styled(dataset, revision, 0, ChartStyle::default())
    }

    /// Installs `dataset` and presentation when either revision changes.
    ///
    /// Mark data is rebuilt on a new `data_revision`; a presentation-only
    /// change reapplies axes and mark options, replacing a mark only when its
    /// kind changed. Returns whether anything was applied.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the plot rejects the axes, the data, or
    /// a series that requests a log axis with non-positive values.
    pub fn set_data_styled(
        &mut self,
        dataset: &Dataset,
        data_revision: u64,
        presentation_revision: u64,
        style: ChartStyle,
    ) -> Result<bool, Error> {
        let data_changed = self.data_revision != Some(data_revision);
        let presentation_changed = self.presentation_revision != Some(presentation_revision);
        if !data_changed && !presentation_changed {
            return Ok(false);
        }

        let Some(first) = dataset.first() else {
            self.clear();
            self.data_revision = Some(data_revision);
            self.presentation_revision = Some(presentation_revision);
            return Ok(true);
        };

        // Validate before touching the plot so a rejected dataset leaves the
        // previous frame intact.
        let log_left = log_axis(dataset, YAxis::Left);
        let log_right = log_axis(dataset, YAxis::Right);
        if log_left {
            validate_log_axis(dataset, YAxis::Left)?;
        }
        if log_right {
            validate_log_axis(dataset, YAxis::Right)?;
        }

        self.plot
            .set_axis(AxisId::X, axis_options(&first.series, style.x))?;
        self.plot.set_axis(
            AxisId::Left,
            y_axis_options(log_left, uses_axis(dataset, YAxis::Left), style.left),
        )?;
        self.plot.set_axis(
            AxisId::Right,
            y_axis_options(log_right, uses_axis(dataset, YAxis::Right), style.right),
        )?;

        if data_changed {
            self.x_scale = if first.series.domain_key() == KeyKind::Timestamp {
                1000.0
            } else {
                1.0
            };
            self.categories = first.series.categories().to_vec();
            if !self.categories.is_empty() {
                let labels: Vec<&str> = self.categories.iter().map(String::as_str).collect();
                self.plot.set_categories(AxisId::X, &labels)?;
            }
        }

        let stacks = stack_ids(dataset);
        for (index, (named, stack)) in dataset.series.iter().zip(&stacks).enumerate() {
            let kind = plot_mark_kind(named.presentation.mark);
            let options = mark_options(&named.presentation, index, *stack);
            match self.marks.get(index).copied() {
                Some(id) if self.plot.mark_kind(id) == Some(kind) => {
                    self.plot.set_mark_options(id, options)?;
                    // A scatter's dot size lives in `MarkData`, so a
                    // presentation change (marker size) must refresh it too.
                    if data_changed || kind == PlotMarkKind::Scatter {
                        self.plot.set_data(
                            id,
                            mark_data(&named.series, self.x_scale, &named.presentation),
                        )?;
                    }
                }
                Some(id) => {
                    // The vendor plot has no kind setter, so a kind switch
                    // replaces the mark at the same series index.
                    self.plot.remove_mark(id)?;
                    let new_id = self.plot.add_mark(kind, options)?;
                    self.marks[index] = new_id;
                    self.plot.set_data(
                        new_id,
                        mark_data(&named.series, self.x_scale, &named.presentation),
                    )?;
                }
                None => {
                    let id = self.plot.add_mark(kind, options)?;
                    self.marks.push(id);
                    self.plot.set_data(
                        id,
                        mark_data(&named.series, self.x_scale, &named.presentation),
                    )?;
                }
            }
        }
        while self.marks.len() > dataset.series.len() {
            if let Some(id) = self.marks.pop() {
                let _ = self.plot.remove_mark(id);
            }
        }

        self.data_revision = Some(data_revision);
        self.presentation_revision = Some(presentation_revision);
        // The axis updates above dropped the explicit view.
        self.applied_revision = None;
        self.synced_view = None;
        if data_changed {
            self.annotations_revision = None;
        }
        Ok(true)
    }
}
