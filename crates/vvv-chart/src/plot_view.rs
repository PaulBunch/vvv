// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! First-party `Plot` view: one plot, one mark and the dataset revision.
//!
//! [`PlotView::set_data`] rebuilds mark columns only when the caller reports a
//! new dataset revision. Viewport changes only move the plot view, so repeated
//! redraws on pan/zoom do not allocate new `MarkData`.

use ferrochart_core::Error;
use ferrochart_core::frame::{Invalidation, LineDash};
use ferrochart_core::geom::{Css, Rgba, SizeCss};
use ferrochart_core::interaction::{InputEvent, InputResult};
use ferrochart_plot::{
    AxisId, AxisOptions, AxisRange, MarkData, MarkId, MarkKind as PlotMarkKind, MarkOptions, Plot,
    PlotOptions, RuleId, RuleLabelPlace, RuleOptions,
};
use vvv_core::{
    Anchor, Annotation, AxisKind, AxisStyle, AxisView, ChartStyle, Color, Dataset, KeyKind,
    LineStyle, MarkKind, NamedSeries, Presentation, SERIES_PALETTE, Series, ViewMode, ViewState,
    Viewport, YAxis,
};

/// A `Plot` reused across frames with data rebuilt only on a new dataset.
#[derive(Debug)]
pub struct PlotView {
    plot: Plot,
    marks: Vec<MarkId>,
    /// Core mark kind per mark; the vendor kind cannot tell bars from histogram.
    mark_kinds: Vec<MarkKind>,
    rules: Vec<RuleId>,
    categories: Vec<String>,
    data_revision: Option<u64>,
    /// Core presentation revision already applied to axes and marks.
    presentation_revision: Option<u64>,
    /// Core viewport revision already applied to the plot.
    applied_revision: Option<u64>,
    /// Core viewport matching the last applied or read-back live view.
    synced_view: Option<ViewState>,
    /// `(annotations generation, data generation)` of the installed rules.
    annotations_revision: Option<(u64, u64)>,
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
            plot: Plot::new(PlotOptions {
                theme: crate::theme::GRUVBOX_DARK.chart_theme(),
                crosshair: true,
                ..PlotOptions::default()
            }),
            marks: Vec::new(),
            mark_kinds: Vec::new(),
            rules: Vec::new(),
            categories: Vec::new(),
            data_revision: None,
            presentation_revision: None,
            applied_revision: None,
            synced_view: None,
            annotations_revision: None,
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
            let core_mark = named.presentation.mark;
            let kind = plot_mark_kind(core_mark);
            let options = mark_options(&named.presentation, index, *stack);
            let core_mark_changed = self.mark_kinds.get(index).copied() != Some(core_mark);
            // Bars and Histogram share the vendor kind, and bins live in the
            // presentation revision, so both need the derived data rebuilt.
            let rebuild_data = data_changed
                || core_mark_changed
                || (core_mark == MarkKind::Histogram && presentation_changed);
            match self.marks.get(index).copied() {
                Some(id) if self.plot.mark_kind(id) == Some(kind) => {
                    self.plot.set_mark_options(id, options)?;
                    if rebuild_data {
                        self.plot
                            .set_data(id, series_mark_data(named, self.x_scale)?)?;
                    }
                }
                Some(id) => {
                    // The vendor plot has no kind setter, so a kind switch
                    // replaces the mark at the same series index.
                    self.plot.remove_mark(id)?;
                    let new_id = self.plot.add_mark(kind, options)?;
                    self.marks[index] = new_id;
                    self.plot
                        .set_data(new_id, series_mark_data(named, self.x_scale)?)?;
                }
                None => {
                    let id = self.plot.add_mark(kind, options)?;
                    self.marks.push(id);
                    self.plot
                        .set_data(id, series_mark_data(named, self.x_scale)?)?;
                }
            }
            if index < self.mark_kinds.len() {
                self.mark_kinds[index] = core_mark;
            } else {
                self.mark_kinds.push(core_mark);
            }
        }
        while self.marks.len() > dataset.series.len() {
            if let Some(id) = self.marks.pop() {
                let _ = self.plot.remove_mark(id);
            }
        }
        self.mark_kinds.truncate(dataset.series.len());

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

    /// Maps `annotations` to plot rules when the annotation or data revision
    /// changes. Viewport changes do not rebuild them.
    ///
    /// Returns whether the rules were rebuilt.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the plot rejects a rule.
    pub fn apply_annotations(
        &mut self,
        annotations: &[Annotation],
        revision: u64,
        data_revision: u64,
    ) -> Result<bool, Error> {
        if self.annotations_revision == Some((revision, data_revision)) {
            return Ok(false);
        }

        let rules: Vec<RuleOptions> = annotations
            .iter()
            .filter_map(|annotation| self.rule_for(annotation))
            .collect();
        self.remove_annotation_rules();
        for rule in rules {
            let id = self.plot.add_rule(rule)?;
            self.rules.push(id);
        }
        self.annotations_revision = Some((revision, data_revision));
        Ok(true)
    }

    fn rule_for(&self, annotation: &Annotation) -> Option<RuleOptions> {
        let style = RuleOptions {
            color: Some(crate::theme::GRUVBOX_DARK.annotation),
            line_width: Css(1.0),
            line_style: LineDash::Solid,
            label_bg: true,
            // Labels live inside the plot, pressed to the graph side of their
            // axis, so they never widen the axis gutter or cover tick labels.
            label_place: RuleLabelPlace::Inside,
            ..RuleOptions::default()
        };
        match annotation {
            Annotation::VerticalLine { x, label } => Some(RuleOptions {
                axis: AxisId::X,
                value: resolve_anchor(x, &self.categories, self.x_scale)?,
                label: label.clone(),
                ..style
            }),
            Annotation::HorizontalLine { y, axis, label } => Some(RuleOptions {
                axis: match axis {
                    YAxis::Left => AxisId::Left,
                    YAxis::Right => AxisId::Right,
                },
                value: *y,
                label: label.clone(),
                ..style
            }),
            Annotation::Zone { x1, x2, label } => {
                let first = resolve_anchor(x1, &self.categories, self.x_scale)?;
                let second = resolve_anchor(x2, &self.categories, self.x_scale)?;
                Some(RuleOptions {
                    axis: AxisId::X,
                    value: first.min(second),
                    to: Some(first.max(second)),
                    label: label.clone(),
                    // A zone label is plain text in the zone colour, so it
                    // reads on the tinted band without a plate.
                    label_bg: false,
                    ..style
                })
            }
        }
    }

    fn remove_annotation_rules(&mut self) {
        for id in self.rules.drain(..) {
            let _ = self.plot.remove_rule(id);
        }
    }

    /// Applies the core desired viewport once per `revision`.
    ///
    /// Kept for callers that only carry X and the right value axis: X and the
    /// right axis become manual and the left axis stays automatic.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the viewport is not finite and increasing.
    pub fn apply_core_view(&mut self, viewport: Viewport, revision: u64) -> Result<bool, Error> {
        self.apply_core_view_state(ViewState::from_viewport_manual(viewport), revision)
    }

    /// Applies the core X view and either fixes the right Y range or lets both
    /// value axes follow their drawn data.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the viewport is not finite and increasing.
    pub fn apply_core_view_auto_y(
        &mut self,
        viewport: Viewport,
        revision: u64,
        y_auto: bool,
    ) -> Result<bool, Error> {
        let view = if y_auto {
            ViewState {
                x: AxisView::manual(viewport.x_min, viewport.x_max),
                left: AxisView::auto(),
                right: AxisView {
                    mode: ViewMode::Auto,
                    min: viewport.y_min,
                    max: viewport.y_max,
                },
            }
        } else {
            ViewState::from_viewport_manual(viewport)
        };
        self.apply_core_view_state(view, revision)
    }

    /// Applies per-axis modes and ranges once per `revision`.
    ///
    /// Every axis returns to its configured range (automatic axes follow the
    /// drawn data), then each manual axis is pinned with [`Plot::set_view`].
    /// An automatic X axis is never pinned.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if a manual range is not finite and
    /// increasing.
    pub fn apply_core_view_state(&mut self, view: ViewState, revision: u64) -> Result<bool, Error> {
        if self.applied_revision == Some(revision) {
            return Ok(false);
        }
        self.plot.fit();
        // The fit event belongs to this command, not to the user.
        for event in self.plot.drain_events() {
            let _ = event;
        }
        for (id, axis, scale) in [
            (AxisId::X, view.x, self.x_scale),
            (AxisId::Left, view.left, 1.0),
            (AxisId::Right, view.right, 1.0),
        ] {
            if axis.mode == ViewMode::Manual {
                self.plot.set_view(id, axis.min * scale, axis.max * scale)?;
            }
        }
        self.applied_revision = Some(revision);
        // Automatic ranges settle during the next frame; the first read-back
        // after rendering sees them.
        self.synced_view = Some(self.live_view_state());
        Ok(true)
    }

    /// Whether the right value axis follows its automatic range.
    #[must_use]
    pub fn y_auto(&self) -> bool {
        self.plot.axis_auto(AxisId::Right)
    }

    /// The live per-axis view, translated from `Plot` units back to core units.
    #[must_use]
    pub fn live_view_state(&self) -> ViewState {
        let view = |id, scale: f64| {
            let (min, max) = self.plot.view(id);
            AxisView {
                mode: if self.plot.axis_auto(id) {
                    ViewMode::Auto
                } else {
                    ViewMode::Manual
                },
                min: min / scale,
                max: max / scale,
            }
        };
        ViewState {
            x: view(AxisId::X, self.x_scale),
            left: view(AxisId::Left, 1.0),
            right: view(AxisId::Right, 1.0),
        }
    }

    /// The live viewport, translated from `Plot` units back to core units.
    #[must_use]
    pub fn live_view(&self) -> Viewport {
        self.live_view_state().viewport()
    }

    /// Returns the live per-axis view when it differs from the last synced one.
    ///
    /// The UI writes the returned value into the core without bumping the
    /// desired-viewport revision, so it is not applied back to the plot.
    pub fn take_engine_view_state(&mut self) -> Option<ViewState> {
        if self.marks.is_empty() {
            return None;
        }
        let live = self.live_view_state();
        if self.synced_view == Some(live) {
            return None;
        }
        self.synced_view = Some(live);
        Some(live)
    }

    /// Returns the live X/right viewport when it differs from the last sync.
    pub fn take_engine_view(&mut self) -> Option<Viewport> {
        self.take_engine_view_state().map(ViewState::viewport)
    }

    /// Forwards a host event to the plot.
    pub fn handle_input(&mut self, event: InputEvent) -> InputResult {
        self.plot.handle_input(event)
    }

    /// Whether the plot has pending redraw work (input, kinetic, data).
    #[must_use]
    pub fn needs_redraw(&self) -> bool {
        self.plot.needs_redraw() != Invalidation::None
    }

    /// Removes the marks and restores default axes, keeping the `Plot` itself.
    pub fn clear(&mut self) {
        for id in self.marks.drain(..) {
            let _ = self.plot.remove_mark(id);
        }
        self.mark_kinds.clear();
        if self.data_revision.take().is_some() {
            let _ = self.plot.set_axis(AxisId::X, AxisOptions::default());
            self.x_scale = 1.0;
        }
        self.remove_annotation_rules();
        self.categories.clear();
        self.presentation_revision = None;
        self.annotations_revision = None;
        self.applied_revision = None;
        self.synced_view = None;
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

fn axis_options(series: &Series, style: AxisStyle) -> AxisOptions {
    let mut options = match (series.axis_kind(), series.domain_key()) {
        (_, KeyKind::Timestamp) => AxisOptions::date(),
        (AxisKind::Categorical, _) => AxisOptions::category(),
        _ => AxisOptions::linear(),
    };
    options.visible = style.visible.unwrap_or(options.visible);
    options.line_visible = style.line_visible.unwrap_or(false);
    options.grid = style
        .grid
        .unwrap_or(series.axis_kind() != AxisKind::Categorical);
    options
}

/// Vendor mark kind for a presentation mark.
fn plot_mark_kind(kind: MarkKind) -> PlotMarkKind {
    match kind {
        MarkKind::Line => PlotMarkKind::Line,
        MarkKind::Area => PlotMarkKind::Area,
        MarkKind::Scatter => PlotMarkKind::Scatter,
        MarkKind::Bars => PlotMarkKind::Bars,
        // Histogram bins in `derived`; both marks draw as vendor bars.
        MarkKind::Histogram => PlotMarkKind::Bars,
    }
}

/// Value-axis options for one side.
fn y_axis_options(log: bool, used: bool, style: AxisStyle) -> AxisOptions {
    let mut options = if log {
        AxisOptions::log()
    } else {
        AxisOptions::linear()
    };
    // Mirror the core's 3% fit padding; bars and areas still snap to zero.
    options.range = AxisRange::Auto {
        include_zero: false,
        margin: 0.03,
    };
    options.visible = style.visible.unwrap_or(used);
    options.line_visible = style.line_visible.unwrap_or(false);
    options.grid = style.grid.unwrap_or(true);
    options
}

/// Whether a visible series requests a log axis on `axis`.
fn log_axis(dataset: &Dataset, axis: YAxis) -> bool {
    dataset.series.iter().any(|named| {
        named.presentation.visible && named.presentation.log && named.presentation.y_axis == axis
    })
}

/// Whether a visible series uses `axis` at all.
fn uses_axis(dataset: &Dataset, axis: YAxis) -> bool {
    dataset
        .series
        .iter()
        .any(|named| named.presentation.visible && named.presentation.y_axis == axis)
}

/// Rejects non-positive values on a log axis before rendering.
fn validate_log_axis(dataset: &Dataset, axis: YAxis) -> Result<(), Error> {
    for named in &dataset.series {
        if !named.presentation.visible || named.presentation.y_axis != axis {
            continue;
        }
        if named.series.points().iter().any(|point| point.y <= 0.0) {
            return Err(Error::InvalidArgument("a log axis needs positive values"));
        }
    }
    Ok(())
}

/// Series color: an explicit presentation color, or the palette by index.
fn resolved_color(presentation: &Presentation, index: usize) -> Color {
    presentation
        .color
        .unwrap_or(SERIES_PALETTE[index % SERIES_PALETTE.len()])
}

/// Derived or raw mark data for one series presentation.
fn series_mark_data(named: &NamedSeries, x_scale: f64) -> Result<MarkData, Error> {
    match named.presentation.mark {
        MarkKind::Histogram => {
            crate::derived::histogram(&named.series, named.presentation.bins, x_scale)
        }
        _ => Ok(mark_data(&named.series, x_scale)),
    }
}

/// Vendor mark data for one core series.
fn mark_data(series: &Series, x_scale: f64) -> MarkData {
    let x = series
        .points()
        .iter()
        .map(|point| point.x * x_scale)
        .collect();
    let y = series.points().iter().map(|point| point.y).collect();
    MarkData::xy(x, y)
}

/// Vendor mark options for one series presentation.
fn mark_options(presentation: &Presentation, index: usize, stack: Option<u32>) -> MarkOptions {
    let base_color = Rgba::hex(resolved_color(presentation, index).to_rgb24());
    // One fill-opacity key for every fill mark: `area` fades through the
    // vendor's `fill_alpha` (its edge stays opaque); bars, histograms and
    // scatter dots carry the alpha on their color. `line` has no fill.
    let fill_alpha = presentation.fill_alpha.unwrap_or(match presentation.mark {
        MarkKind::Area => 0.30,
        _ => 1.0,
    });
    let color = match presentation.mark {
        MarkKind::Area | MarkKind::Line => base_color,
        MarkKind::Scatter | MarkKind::Bars | MarkKind::Histogram => {
            base_color.with_alpha((fill_alpha * 255.0).round() as u8)
        }
    };
    MarkOptions {
        y_axis: match presentation.y_axis {
            YAxis::Left => AxisId::Left,
            YAxis::Right => AxisId::Right,
        },
        color: Some(color),
        line_width: Css(presentation.line_width),
        line_style: match presentation.line_style {
            LineStyle::Solid => LineDash::Solid,
            LineStyle::Dashed => LineDash::Dashed,
            LineStyle::Dotted => LineDash::Dotted,
        },
        fill_alpha,
        base_value: presentation.base,
        step_line: presentation.step,
        stack,
        band: presentation
            .band
            .unwrap_or(if presentation.mark == MarkKind::Histogram {
                1.0
            } else {
                f32::NAN
            }),
        visible: presentation.visible,
        ..MarkOptions::default()
    }
}

/// Stack ids by presentation stack name, numbered from 1 in first-seen order.
fn stack_ids(dataset: &Dataset) -> Vec<Option<u32>> {
    let mut names: Vec<&str> = Vec::new();
    dataset
        .series
        .iter()
        .map(|named| {
            let name = named.presentation.stack.as_deref()?;
            let index = match names.iter().position(|existing| *existing == name) {
                Some(index) => index,
                None => {
                    names.push(name);
                    names.len() - 1
                }
            };
            u32::try_from(index).ok().and_then(|id| id.checked_add(1))
        })
        .collect()
}

/// Resolves a logical anchor to plot-axis units.
///
/// Category keys become the current slot center, so prepending history shifts
/// the slot without changing the persisted key.
fn resolve_anchor(anchor: &Anchor, categories: &[String], x_scale: f64) -> Option<f64> {
    match anchor {
        Anchor::Continuous(x) => Some(x * x_scale),
        Anchor::Timestamp(timestamp) => Some(*timestamp as f64 * x_scale),
        Anchor::Category(key) => categories
            .iter()
            .position(|category| category == key)
            .map(|index| index as f64 + 0.5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrochart_plot::AxisFormat;
    use vvv_core::{NamedSeries, Point};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn dataset(series: &Series) -> Dataset {
        Dataset::new("test", vec![NamedSeries::new("y", series.clone())])
    }

    fn numeric_series() -> Series {
        let points = (0..64)
            .map(|i| Point {
                x: i as f64,
                y: (i as f64 * 0.2).sin(),
            })
            .collect();
        Series::new(points, AxisKind::ContinuousNumeric, KeyKind::Number)
    }

    fn constant_series(value: f64) -> Series {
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

        assert!(view.set_data(&dataset(&series), 1)?);
        assert!(!view.set_data(&dataset(&series), 1)?);

        assert!(view.apply_core_view(full(), 1)?);
        assert!(!view.apply_core_view(
            Viewport {
                x_min: 10.0,
                x_max: 20.0,
                ..full()
            },
            1
        )?);

        for (revision, viewport) in [
            (2, full()),
            (
                3,
                Viewport {
                    x_min: 10.0,
                    x_max: 20.0,
                    ..full()
                },
            ),
        ] {
            view.apply_core_view(viewport, revision)?;
            assert!(!view.set_data(&dataset(&series), 1)?);
        }
        assert!(view.set_data(&dataset(&series), 2)?);
        Ok(())
    }

    #[test]
    fn multiple_series_get_one_mark_and_palette_color_each() -> TestResult {
        let first = numeric_series();
        let second = Series::new(
            first
                .points()
                .iter()
                .map(|point| Point {
                    x: point.x,
                    y: point.y + 1.0,
                })
                .collect(),
            AxisKind::ContinuousNumeric,
            KeyKind::Number,
        );
        let dataset = Dataset::new(
            "test",
            vec![NamedSeries::new("a", first), NamedSeries::new("b", second)],
        );

        let mut view = PlotView::new();
        assert!(view.set_data(&dataset, 1)?);
        let marks: Vec<MarkId> = view.plot().marks().collect();
        assert_eq!(marks.len(), 2);
        let colors: Vec<_> = marks
            .iter()
            .filter_map(|id| view.plot().mark_options(*id).and_then(|opts| opts.color))
            .collect();
        assert_eq!(
            colors,
            [
                crate::theme::GRUVBOX_DARK.series[0],
                crate::theme::GRUVBOX_DARK.series[1],
            ]
        );
        assert_eq!(
            view.plot().mark_data(marks[1]).map(|data| data.x.len()),
            Some(64)
        );

        // A later dataset with fewer series drops the extra mark.
        let single = Dataset::new("one", vec![NamedSeries::new("a", numeric_series())]);
        assert!(view.set_data(&single, 2)?);
        assert_eq!(view.plot().marks().count(), 1);
        Ok(())
    }

    #[test]
    fn presentation_maps_color_width_dash_and_axis() -> TestResult {
        let mut named = NamedSeries::new("a", numeric_series());
        named.presentation.color = Some(Color::hex(0x12_3456));
        named.presentation.line_width = 3.5;
        named.presentation.line_style = LineStyle::Dashed;
        named.presentation.y_axis = YAxis::Left;
        let dataset = Dataset::new("test", vec![named]);

        let mut view = PlotView::new();
        assert!(view.set_data(&dataset, 1)?);
        let id = view.marks.first().copied().ok_or("no mark")?;
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert_eq!(options.color, Some(Rgba::hex(0x12_3456)));
        assert_eq!(options.line_width, Css(3.5));
        assert_eq!(options.line_style, LineDash::Dashed);
        assert_eq!(options.y_axis, AxisId::Left);
        assert!(view.plot().axis(AxisId::Left).visible);

        // Option-only changes keep the mark id and its data.
        let mut named = dataset.series[0].clone();
        named.presentation.line_width = 1.0;
        assert!(view.set_data(&Dataset::new("test", vec![named]), 2)?);
        assert_eq!(view.marks.first().copied(), Some(id));
        assert_eq!(view.plot().mark_data(id).map(|data| data.y.len()), Some(64));
        Ok(())
    }

    #[test]
    fn presentation_maps_area_fill_and_step() -> TestResult {
        let mut named = NamedSeries::new("a", numeric_series());
        named.presentation.mark = MarkKind::Area;
        named.presentation.fill_alpha = Some(0.4);
        named.presentation.base = 100.0;
        named.presentation.step = true;
        let dataset = Dataset::new("test", vec![named]);

        let mut view = PlotView::new();
        assert!(view.set_data(&dataset, 1)?);
        let id = *view.marks.first().ok_or("no mark")?;
        assert_eq!(view.plot().mark_kind(id), Some(PlotMarkKind::Area));
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert!((options.fill_alpha - 0.4).abs() < f32::EPSILON);
        // The area edge stays opaque; only the fill fades.
        assert_eq!(options.color.ok_or("no color")?.a, 255);
        assert_eq!(options.base_value, 100.0);
        assert!(options.step_line);
        Ok(())
    }

    #[test]
    fn fill_alpha_applies_to_fill_marks_but_not_lines() -> TestResult {
        let mut view = PlotView::new();

        let mut bars = NamedSeries::new("a", numeric_series());
        bars.presentation.mark = MarkKind::Bars;
        bars.presentation.fill_alpha = Some(0.5);
        view.set_data(&Dataset::new("test", vec![bars]), 1)?;
        let id = *view.marks.first().ok_or("no mark")?;
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert_eq!(options.color.ok_or("no color")?.a, 128);

        let mut line = NamedSeries::new("a", numeric_series());
        line.presentation.fill_alpha = Some(0.5);
        view.set_data(&Dataset::new("test", vec![line]), 2)?;
        let id = *view.marks.first().ok_or("no mark")?;
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert_eq!(options.color.ok_or("no color")?.a, 255, "line has no fill");

        // Unset: bars stay opaque, area falls back to binjr's 0.30.
        let mut bars = NamedSeries::new("a", numeric_series());
        bars.presentation.mark = MarkKind::Bars;
        view.set_data(&Dataset::new("test", vec![bars]), 3)?;
        let id = *view.marks.first().ok_or("no mark")?;
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert_eq!(options.color.ok_or("no color")?.a, 255);
        assert!((options.fill_alpha - 1.0).abs() < f32::EPSILON);

        let mut area = NamedSeries::new("a", numeric_series());
        area.presentation.mark = MarkKind::Area;
        view.set_data(&Dataset::new("test", vec![area]), 4)?;
        let id = *view.marks.first().ok_or("no mark")?;
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert!((options.fill_alpha - 0.30).abs() < f32::EPSILON);
        Ok(())
    }

    #[test]
    fn histogram_mark_plots_bin_counts_on_the_x_axis() -> TestResult {
        let series = Series::new(
            vec![
                Point { x: 0.0, y: 10.0 },
                Point { x: 1.0, y: 20.0 },
                Point { x: 2.0, y: 30.0 },
                Point { x: 3.0, y: 40.0 },
            ],
            AxisKind::ContinuousNumeric,
            KeyKind::Number,
        );
        let mut named = NamedSeries::new("a", series);
        named.presentation.mark = MarkKind::Histogram;
        named.presentation.bins = 2;

        let mut view = PlotView::new();
        assert!(view.set_data(&Dataset::new("test", vec![named]), 1)?);
        let id = *view.marks.first().ok_or("no mark")?;
        assert_eq!(view.plot().mark_kind(id), Some(PlotMarkKind::Bars));
        let data = view.plot().mark_data(id).ok_or("no data")?;
        assert_eq!(data.x, [0.75, 2.25], "bin centers");
        assert_eq!(data.y, [2.0, 2.0], "bin counts");
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert_eq!(options.band, 1.0, "histogram bins touch");
        Ok(())
    }

    #[test]
    fn histogram_rebuilds_when_bins_change_without_new_data() -> TestResult {
        let series = numeric_series();
        let mut named = NamedSeries::new("a", series.clone());
        named.presentation.mark = MarkKind::Histogram;
        named.presentation.bins = 2;
        let data = Dataset::new("test", vec![named]);

        let mut view = PlotView::new();
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        let id = *view.marks.first().ok_or("no mark")?;
        let data_x = view.plot().mark_data(id).ok_or("no data")?.x.clone();
        assert_eq!(data_x.len(), 2);

        let mut updated = data.clone();
        updated.series[0].presentation.bins = 5;
        assert!(view.set_data_styled(&updated, 1, 2, ChartStyle::default())?);
        let after = view.plot().mark_data(id).ok_or("no data")?;
        assert_eq!(after.x.len(), 5);
        assert_eq!(after.y.iter().sum::<f64>(), series.points().len() as f64);
        Ok(())
    }

    #[test]
    fn histogram_of_an_empty_series_is_empty() -> TestResult {
        let mut named = NamedSeries::new(
            "a",
            Series::new(Vec::new(), AxisKind::ContinuousNumeric, KeyKind::Number),
        );
        named.presentation.mark = MarkKind::Histogram;

        let mut view = PlotView::new();
        assert!(view.set_data(&Dataset::new("test", vec![named]), 1)?);
        let id = *view.marks.first().ok_or("no mark")?;
        let data = view.plot().mark_data(id).ok_or("no data")?;
        assert!(data.x.is_empty());
        assert!(data.y.is_empty());
        Ok(())
    }

    #[test]
    fn bars_and_histogram_switch_data_without_a_new_dataset() -> TestResult {
        let series = numeric_series();
        let mut named = NamedSeries::new("a", series.clone());
        named.presentation.mark = MarkKind::Bars;
        let bars = Dataset::new("test", vec![named]);

        let mut view = PlotView::new();
        view.set_data_styled(&bars, 1, 1, ChartStyle::default())?;
        let id = *view.marks.first().ok_or("no mark")?;
        assert_eq!(
            view.plot().mark_data(id).map(|data| data.x.len()),
            Some(series.points().len())
        );

        let mut histogram = bars.clone();
        histogram.series[0].presentation.mark = MarkKind::Histogram;
        histogram.series[0].presentation.bins = 4;
        assert!(view.set_data_styled(&histogram, 1, 2, ChartStyle::default())?);
        assert_eq!(view.marks.first().copied(), Some(id), "vendor Bars reused");
        assert_eq!(view.plot().mark_data(id).map(|data| data.x.len()), Some(4));

        assert!(view.set_data_styled(&bars, 1, 3, ChartStyle::default())?);
        assert_eq!(
            view.plot().mark_data(id).map(|data| data.x.len()),
            Some(series.points().len())
        );
        Ok(())
    }

    #[test]
    fn histogram_and_bars_apply_band() -> TestResult {
        let mut named = NamedSeries::new("a", numeric_series());
        named.presentation.mark = MarkKind::Histogram;
        let data = Dataset::new("test", vec![named]);

        let mut view = PlotView::new();
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        let id = *view.marks.first().ok_or("no mark")?;
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert_eq!(options.band, 1.0);

        let mut custom = data.clone();
        custom.series[0].presentation.band = Some(0.4);
        view.set_data_styled(&custom, 1, 2, ChartStyle::default())?;
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert_eq!(options.band, 0.4);

        let mut bars = Dataset::new("bars", vec![NamedSeries::new("a", numeric_series())]);
        bars.series[0].presentation.band = Some(0.6);
        view.set_data_styled(&bars, 2, 1, ChartStyle::default())?;
        let id = *view.marks.first().ok_or("no mark")?;
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert_eq!(options.band, 0.6);

        let default_bars = Dataset::new("default", vec![NamedSeries::new("a", numeric_series())]);
        view.set_data_styled(&default_bars, 3, 1, ChartStyle::default())?;
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert!(options.band.is_nan(), "bars keep the vendor default gap");
        Ok(())
    }

    #[test]
    fn auto_y_refits_each_axis_after_a_series_moves() -> TestResult {
        use ferrochart_core::testing::MonoMeasurer;

        let bars = |name: &str| {
            let mut named = NamedSeries::new(
                name,
                Series::new(
                    vec![Point { x: 0.0, y: 1.0 }, Point { x: 1.0, y: 1.0 }],
                    AxisKind::ContinuousNumeric,
                    KeyKind::Number,
                ),
            );
            named.presentation.mark = MarkKind::Bars;
            named.presentation.stack = Some("total".to_string());
            named
        };
        let mut histogram = NamedSeries::new(
            "hist",
            Series::new(
                (0..64)
                    .map(|index| Point {
                        x: index as f64,
                        y: 1.0,
                    })
                    .collect(),
                AxisKind::ContinuousNumeric,
                KeyKind::Number,
            ),
        );
        histogram.presentation.mark = MarkKind::Histogram;
        histogram.presentation.bins = 2;
        let data = Dataset::new("test", vec![bars("a"), bars("b"), histogram]);
        let viewport = Viewport {
            x_min: 0.0,
            x_max: 63.0,
            y_min: 0.0,
            y_max: 33.0,
        };

        let mut view = PlotView::new();
        view.resize(400, 240);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        view.apply_core_view_auto_y(viewport, 1, true)?;
        view.plot_mut().build_frame(0.0, &MonoMeasurer);
        let right_before = view.plot().view(AxisId::Right).1;
        assert!(
            right_before > 10.0,
            "histogram counts should reach the right axis: {right_before}"
        );

        let mut moved = data.clone();
        moved.series[2].presentation.y_axis = YAxis::Left;
        view.set_data_styled(&moved, 1, 2, ChartStyle::default())?;
        view.apply_core_view_auto_y(viewport, 1, true)?;
        view.plot_mut().build_frame(0.0, &MonoMeasurer);
        let right_after = view.plot().view(AxisId::Right).1;
        let left_after = view.plot().view(AxisId::Left).1;
        assert!(
            right_after < 5.0,
            "right axis dropped the histogram: {right_after}"
        );
        assert!(
            left_after > 10.0,
            "left axis picked up the histogram: {left_after}"
        );
        Ok(())
    }

    #[test]
    fn applies_auto_x_and_y_axes() -> TestResult {
        use ferrochart_core::testing::MonoMeasurer;

        let data = dataset(&numeric_series());
        let mut view = PlotView::new();
        view.resize(400, 240);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        assert!(view.apply_core_view_state(ViewState::default(), 1)?);
        view.plot_mut().build_frame(0.0, &MonoMeasurer);

        assert!(view.plot().axis_auto(AxisId::X));
        assert!(view.plot().axis_auto(AxisId::Left));
        assert!(view.plot().axis_auto(AxisId::Right));
        // An automatic X is handed to the data, never pinned by the host.
        let (x_min, x_max) = view.plot().view(AxisId::X);
        assert!(x_max > x_min);
        Ok(())
    }

    #[test]
    fn applies_manual_ranges_per_axis() -> TestResult {
        use ferrochart_core::testing::MonoMeasurer;

        let mut left = NamedSeries::new("left", numeric_series());
        left.presentation.y_axis = YAxis::Left;
        let mut right = NamedSeries::new("right", numeric_series());
        right.presentation.y_axis = YAxis::Right;
        let data = Dataset::new("test", vec![left, right]);

        let mut view = PlotView::new();
        view.resize(400, 240);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        let state = ViewState {
            x: AxisView::manual(10.0, 20.0),
            left: AxisView::manual(-4.0, 4.0),
            right: AxisView::manual(0.0, 100.0),
        };
        assert!(view.apply_core_view_state(state, 1)?);
        view.plot_mut().build_frame(0.0, &MonoMeasurer);

        assert!(!view.plot().axis_auto(AxisId::X));
        assert!(!view.plot().axis_auto(AxisId::Left));
        assert!(!view.plot().axis_auto(AxisId::Right));
        assert_eq!(view.plot().view(AxisId::X), (10.0, 20.0));
        assert_eq!(view.plot().view(AxisId::Left), (-4.0, 4.0));
        assert_eq!(view.plot().view(AxisId::Right), (0.0, 100.0));
        Ok(())
    }

    #[test]
    fn manual_x_does_not_pin_an_auto_y() -> TestResult {
        use ferrochart_core::testing::MonoMeasurer;

        let data = dataset(&numeric_series());
        let mut view = PlotView::new();
        view.resize(400, 240);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        let state = ViewState {
            x: AxisView::manual(10.0, 20.0),
            left: AxisView::auto(),
            right: AxisView::auto(),
        };
        view.apply_core_view_state(state, 1)?;
        view.plot_mut().build_frame(0.0, &MonoMeasurer);

        assert_eq!(view.plot().view(AxisId::X), (10.0, 20.0));
        assert!(!view.plot().axis_auto(AxisId::X));
        assert!(view.plot().axis_auto(AxisId::Left));
        assert!(view.plot().axis_auto(AxisId::Right));
        Ok(())
    }

    #[test]
    fn manual_y_stays_fixed_across_presentation_changes() -> TestResult {
        use ferrochart_core::testing::MonoMeasurer;

        let data = dataset(&numeric_series());
        let mut view = PlotView::new();
        view.resize(400, 240);
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        assert!(view.apply_core_view_auto_y(full(), 1, false)?);

        let mut updated = data.clone();
        updated.series[0].presentation.line_width = 4.0;
        view.set_data_styled(&updated, 1, 2, ChartStyle::default())?;
        view.apply_core_view_auto_y(full(), 1, false)?;
        view.plot_mut().build_frame(0.0, &MonoMeasurer);
        assert_eq!(
            view.plot().view(AxisId::Right),
            (full().y_min, full().y_max)
        );
        Ok(())
    }

    #[test]
    fn chart_style_maps_axis_flags() -> TestResult {
        let side = AxisStyle {
            visible: Some(false),
            line_visible: Some(true),
            grid: Some(false),
        };
        let style = ChartStyle {
            x: side,
            left: side,
            right: side,
        };
        let mut view = PlotView::new();
        assert!(view.set_data_styled(&dataset(&numeric_series()), 1, 1, style)?);
        for id in [AxisId::X, AxisId::Right] {
            let axis = view.plot().axis(id);
            assert!(!axis.visible, "{id:?} labels");
            assert!(axis.line_visible, "{id:?} line");
            assert!(!axis.grid, "{id:?} grid");
        }
        Ok(())
    }

    #[test]
    fn chart_style_targets_each_axis_independently() -> TestResult {
        let data = dataset(&numeric_series());
        let mut view = PlotView::new();

        // X-only chrome leaves both Y sides at their defaults.
        let style = ChartStyle {
            x: AxisStyle {
                visible: Some(false),
                line_visible: Some(true),
                grid: Some(false),
            },
            ..ChartStyle::default()
        };
        view.set_data_styled(&data, 1, 1, style)?;
        let x = view.plot().axis(AxisId::X);
        assert!(!x.visible, "X labels");
        assert!(x.line_visible, "X line");
        assert!(!x.grid, "X grid");
        let right = view.plot().axis(AxisId::Right);
        assert!(right.visible, "Y labels keep their default");
        assert!(!right.line_visible, "Y line keeps its default");
        assert!(right.grid, "Y grid keeps its default");

        // A grid flag on both Y sides follows the shared horizontal grid.
        let style = ChartStyle {
            left: AxisStyle {
                grid: Some(false),
                ..AxisStyle::default()
            },
            right: AxisStyle {
                grid: Some(false),
                ..AxisStyle::default()
            },
            ..ChartStyle::default()
        };
        view.set_data_styled(&data, 1, 2, style)?;
        assert!(!view.plot().axis(AxisId::Left).grid, "left grid");
        assert!(!view.plot().axis(AxisId::Right).grid, "right grid");
        assert!(view.plot().axis(AxisId::X).grid, "X grid keeps its default");
        Ok(())
    }

    #[test]
    fn auto_grid_follows_the_axis_kind() -> TestResult {
        let mut view = PlotView::new();
        view.set_data_styled(&dataset(&numeric_series()), 1, 1, ChartStyle::default())?;
        assert!(view.plot().axis(AxisId::X).grid, "numeric X grid");
        assert!(view.plot().axis(AxisId::Right).grid, "numeric Y grid");

        let timestamp = Series::new(
            vec![
                Point { x: 0.0, y: 1.0 },
                Point {
                    x: 86_400.0,
                    y: 2.0,
                },
            ],
            AxisKind::ContinuousDateTime,
            KeyKind::Timestamp,
        );
        let dated = Dataset::new("d", vec![NamedSeries::new("y", timestamp)]);
        view.set_data_styled(&dated, 2, 1, ChartStyle::default())?;
        assert!(view.plot().axis(AxisId::X).grid, "date X grid");

        let category = Series::with_categories(
            vec![Point { x: 0.0, y: 1.0 }, Point { x: 1.0, y: 2.0 }],
            AxisKind::Categorical,
            KeyKind::Category,
            vec!["a".to_string(), "b".to_string()],
        );
        let cats = Dataset::new("c", vec![NamedSeries::new("y", category)]);
        view.set_data_styled(&cats, 3, 1, ChartStyle::default())?;
        assert!(!view.plot().axis(AxisId::X).grid, "category X grid");
        Ok(())
    }

    #[test]
    fn auto_hides_unused_y_axis_and_explicit_visibility_shows_it() -> TestResult {
        let data = dataset(&numeric_series());
        let mut view = PlotView::new();
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        assert!(!view.plot().axis(AxisId::Left).visible);
        assert!(view.plot().axis(AxisId::Right).visible);

        let style = ChartStyle {
            x: AxisStyle {
                visible: Some(true),
                ..AxisStyle::default()
            },
            left: AxisStyle {
                visible: Some(true),
                ..AxisStyle::default()
            },
            right: AxisStyle {
                visible: Some(true),
                ..AxisStyle::default()
            },
        };
        view.set_data_styled(&data, 1, 2, style)?;
        let left = view.plot().axis(AxisId::Left);
        assert!(left.visible);
        assert!(!left.line_visible, "axis lines stay hidden under auto");
        Ok(())
    }

    #[test]
    fn auto_keeps_axis_lines_hidden() -> TestResult {
        let data = dataset(&numeric_series());
        let mut view = PlotView::new();
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        for id in [AxisId::X, AxisId::Right] {
            let axis = view.plot().axis(id);
            assert!(axis.visible, "{id:?} labels");
            assert!(!axis.line_visible, "{id:?} line is hidden by default");
        }

        let side = AxisStyle {
            line_visible: Some(true),
            ..AxisStyle::default()
        };
        let style = ChartStyle {
            x: side,
            left: side,
            right: side,
        };
        view.set_data_styled(&data, 1, 2, style)?;
        for id in [AxisId::X, AxisId::Right] {
            assert!(view.plot().axis(id).line_visible, "{id:?} line shown");
        }
        Ok(())
    }

    #[test]
    fn presentation_revision_updates_marks_without_a_new_dataset() -> TestResult {
        let mut series = NamedSeries::new("a", numeric_series());
        series.presentation.color = Some(Color::hex(0x12_3456));
        let data = Dataset::new("test", vec![series]);
        let mut view = PlotView::new();
        assert!(view.set_data_styled(&data, 1, 1, ChartStyle::default())?);
        let id = *view.marks.first().ok_or("no mark")?;
        let before = view.plot().mark_data(id).ok_or("no data")?;
        let (x_before, y_before) = (before.x.clone(), before.y.clone());

        let mut updated = data.clone();
        updated.series[0].presentation.line_width = 4.0;
        updated.series[0].presentation.color = Some(Color::hex(0xFF_0000));
        assert!(view.set_data_styled(&updated, 1, 2, ChartStyle::default())?);
        assert_eq!(view.marks.first().copied(), Some(id));
        let options = view.plot().mark_options(id).ok_or("no options")?;
        assert_eq!(options.line_width, Css(4.0));
        assert_eq!(options.color, Some(Rgba::hex(0xFF_0000)));
        let after = view.plot().mark_data(id).ok_or("no data")?;
        assert_eq!(after.x, x_before);
        assert_eq!(after.y, y_before);

        assert!(!view.set_data_styled(&updated, 1, 2, ChartStyle::default())?);

        let mut switched = updated.clone();
        switched.series[0].presentation.mark = MarkKind::Scatter;
        assert!(view.set_data_styled(&switched, 1, 3, ChartStyle::default())?);
        let new_id = *view.marks.first().ok_or("no mark")?;
        assert_eq!(view.plot().mark_kind(new_id), Some(PlotMarkKind::Scatter));
        assert_eq!(
            view.plot().mark_data(new_id).map(|data| data.y.len()),
            Some(64)
        );
        Ok(())
    }

    #[test]
    fn explicit_palette_color_on_a_later_series_is_kept() -> TestResult {
        let mut explicit = NamedSeries::new("b", numeric_series());
        explicit.presentation.color = Some(SERIES_PALETTE[0]);
        let data = Dataset::new(
            "test",
            vec![NamedSeries::new("a", numeric_series()), explicit],
        );
        let mut view = PlotView::new();
        view.set_data_styled(&data, 1, 1, ChartStyle::default())?;
        let id = *view.marks.get(1).ok_or("no mark")?;
        let color = view
            .plot()
            .mark_options(id)
            .and_then(|options| options.color);
        assert_eq!(color, Some(Rgba::hex(SERIES_PALETTE[0].to_rgb24())));
        Ok(())
    }

    #[test]
    fn mark_switch_keeps_data_and_annotations() -> TestResult {
        let mut named = NamedSeries::new("a", numeric_series());
        named.presentation.mark = MarkKind::Line;
        let mut view = PlotView::new();
        assert!(view.set_data(&Dataset::new("test", vec![named.clone()]), 1)?);
        let old = view.marks.first().copied().ok_or("no mark")?;
        let data = view.plot().mark_data(old).ok_or("no data")?;
        let (x_before, y_before) = (data.x.clone(), data.y.clone());

        let annotation = Annotation::VerticalLine {
            x: Anchor::Continuous(10.0),
            label: Some("entry".to_string()),
        };
        assert!(view.apply_annotations(std::slice::from_ref(&annotation), 1, 1)?);
        assert_eq!(view.rules.len(), 1);

        named.presentation.mark = MarkKind::Scatter;
        assert!(view.set_data(&Dataset::new("test", vec![named]), 2)?);

        let new = view.marks.first().copied().ok_or("no mark")?;
        assert_eq!(view.plot().mark_kind(new), Some(PlotMarkKind::Scatter));
        let data = view.plot().mark_data(new).ok_or("no data")?;
        assert_eq!(data.x, x_before);
        assert_eq!(data.y, y_before);
        assert_eq!(view.marks.len(), 1, "the index slot is reused");

        // The caller reinstalls annotations for the new data revision; the
        // logical anchor is unchanged, so the rule resolves the same way.
        assert!(view.apply_annotations(&[annotation], 1, 2)?);
        assert_eq!(view.rules.len(), 1);
        Ok(())
    }

    #[test]
    fn log_axis_rejects_non_positive_values() -> TestResult {
        let mut named = NamedSeries::new("a", constant_series(0.0));
        named.presentation.log = true;
        let mut view = PlotView::new();
        let result = view.set_data(&Dataset::new("test", vec![named]), 1);
        assert!(matches!(result, Err(Error::InvalidArgument(_))));
        assert_eq!(
            view.data_revision(),
            None,
            "a rejected dataset is not installed"
        );

        let mut named = NamedSeries::new("a", constant_series(2.0));
        named.presentation.log = true;
        assert!(view.set_data(&Dataset::new("test", vec![named]), 2)?);
        assert_eq!(
            view.plot().axis(AxisId::Right).kind,
            ferrochart_plot::AxisKind::Log
        );
        Ok(())
    }

    #[test]
    fn stacked_bars_extend_the_axis_beyond_overlay() -> TestResult {
        use ferrochart_core::testing::MonoMeasurer;

        fn bars(stack: Option<&str>) -> Dataset {
            let stack = stack.map(str::to_string);
            let mut a = NamedSeries::new("a", constant_series(1.0));
            a.presentation.mark = MarkKind::Bars;
            a.presentation.stack = stack.clone();
            let mut b = NamedSeries::new("b", constant_series(1.0));
            b.presentation.mark = MarkKind::Bars;
            b.presentation.stack = stack;
            Dataset::new("test", vec![a, b])
        }

        let mut overlay = PlotView::new();
        overlay.resize(400, 240);
        overlay.set_data(&bars(None), 1)?;
        overlay.plot_mut().build_frame(0.0, &MonoMeasurer);
        let overlay_top = overlay.plot().view(AxisId::Right).1;

        let mut stacked = PlotView::new();
        stacked.resize(400, 240);
        stacked.set_data(&bars(Some("volume")), 1)?;
        stacked.plot_mut().build_frame(0.0, &MonoMeasurer);
        let stacked_top = stacked.plot().view(AxisId::Right).1;

        assert!(overlay_top < 1.5, "overlay top {overlay_top}");
        assert!(stacked_top > 1.5, "stacked top {stacked_top}");
        assert!(stacked_top > overlay_top + 0.5);
        Ok(())
    }

    #[test]
    fn categorical_view_shows_the_last_slot() -> TestResult {
        use ferrochart_core::testing::MonoMeasurer;

        let series = Series::with_categories(
            vec![
                Point { x: 0.0, y: 1.0 },
                Point { x: 1.0, y: 2.0 },
                Point { x: 2.0, y: 3.0 },
            ],
            AxisKind::Categorical,
            KeyKind::Category,
            vec!["a".to_string(), "b".to_string(), "c".to_string()],
        );
        let dataset = Dataset::new("test", vec![NamedSeries::new("y", series)]);
        let mut view = PlotView::new();
        view.resize(400, 240);
        view.set_data(&dataset, 1)?;
        view.apply_core_view(
            Viewport {
                x_min: -0.09,
                x_max: 3.09,
                y_min: 0.0,
                y_max: 4.0,
            },
            1,
        )?;
        view.plot_mut().build_frame(0.0, &MonoMeasurer);

        // The last point sits at slot center 2.5 and must stay inside the plot.
        let area = view.plot().layout().plot;
        let x = view
            .plot()
            .value_to_px(AxisId::X, 2.5)
            .ok_or("x has no position")?
            .to_css(1.0)
            .0;
        assert!(
            x >= area.x && x <= area.right(),
            "last category at {x} is outside {area:?}"
        );
        Ok(())
    }

    #[test]
    fn viewport_change_moves_the_visible_range() -> TestResult {
        let series = numeric_series();
        let mut view = PlotView::new();
        view.set_data(&dataset(&series), 1)?;

        view.apply_core_view(full(), 1)?;
        assert_eq!(view.plot().view(AxisId::X), (0.0, 63.0));

        view.apply_core_view(
            Viewport {
                x_min: 10.0,
                x_max: 20.0,
                ..full()
            },
            2,
        )?;
        assert_eq!(view.plot().view(AxisId::X), (10.0, 20.0));
        Ok(())
    }

    #[test]
    fn keyboard_navigation_moves_the_visible_range() -> TestResult {
        use ferrochart_core::interaction::{InputEvent, Key, Modifiers};
        use ferrochart_core::testing::MonoMeasurer;

        let series = numeric_series();
        let mut view = PlotView::new();
        view.set_data(&dataset(&series), 1)?;
        view.apply_core_view(full(), 1)?;
        // Key navigation uses the plot rectangle, so lay it out first.
        view.resize(320, 200);
        view.plot_mut().build_frame(0.0, &MonoMeasurer);
        let pressed = |key| InputEvent::Key {
            key,
            pressed: true,
            mods: Modifiers::default(),
        };

        let before = view.live_view();
        view.handle_input(pressed(Key::ArrowLeft));
        let panned = view.live_view();
        assert!(panned.x_min < before.x_min && panned.x_max < before.x_max);

        view.handle_input(pressed(Key::End));
        assert_eq!(view.live_view().x_max, 63.0);
        view.handle_input(pressed(Key::Home));
        assert_eq!(view.live_view().x_min, 0.0);
        Ok(())
    }

    #[test]
    fn engine_view_is_read_back_once() -> TestResult {
        let series = numeric_series();
        let mut view = PlotView::new();
        view.set_data(&dataset(&series), 1)?;
        view.apply_core_view(full(), 1)?;
        assert_eq!(view.take_engine_view(), None);

        // Simulate an interactive pan inside the engine.
        view.plot_mut().set_view(AxisId::X, 5.0, 12.0)?;
        assert_eq!(
            view.take_engine_view(),
            Some(Viewport {
                x_min: 5.0,
                x_max: 12.0,
                ..full()
            })
        );
        assert_eq!(view.take_engine_view(), None);
        Ok(())
    }

    #[test]
    fn hit_test_finds_the_point_under_the_pointer() -> TestResult {
        use ferrochart_core::geom::PointCss;
        use ferrochart_core::testing::MonoMeasurer;

        let series = numeric_series();
        let mut view = PlotView::new();
        view.resize(400, 240);
        view.set_data(&dataset(&series), 1)?;
        view.apply_core_view(full(), 1)?;
        view.plot_mut().build_frame(0.0, &MonoMeasurer);

        let plot = view.plot();
        let x = plot
            .value_to_px(AxisId::X, 20.0)
            .ok_or("x has no position")?;
        let expected_y = (20.0_f64 * 0.2).sin();
        let y = plot
            .value_to_px(AxisId::Right, expected_y)
            .ok_or("y has no position")?;
        let hit = plot
            .hit_test(PointCss {
                x: x.to_css(1.0).0,
                y: y.to_css(1.0).0,
            })
            .ok_or("no point under the pointer")?;

        assert_eq!(hit.index, 20);
        assert!((hit.x - 20.0).abs() < 1e-9);
        assert!((hit.y - expected_y).abs() < 1e-9);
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
        view.set_data(&dataset(&series), 1)?;

        assert_eq!(
            view.plot().axis(AxisId::X).format,
            AxisFormat::Date { utc_offset_min: 0 }
        );

        view.apply_core_view(
            Viewport {
                x_min: seconds,
                x_max: seconds + 86_400.0,
                y_min: 0.0,
                y_max: 3.0,
            },
            1,
        )?;
        assert_eq!(
            view.plot().view(AxisId::X),
            (seconds * 1000.0, (seconds + 86_400.0) * 1000.0)
        );
        Ok(())
    }

    #[test]
    fn annotations_rebuild_only_on_annotation_or_data_change() -> TestResult {
        let series = numeric_series();
        let mut view = PlotView::new();
        view.set_data(&dataset(&series), 1)?;
        let annotations = [
            Annotation::VerticalLine {
                x: Anchor::Continuous(5.0),
                label: Some("entry".to_string()),
            },
            Annotation::HorizontalLine {
                y: 2.0,
                axis: YAxis::Right,
                label: None,
            },
            Annotation::Zone {
                x1: Anchor::Continuous(10.0),
                x2: Anchor::Continuous(20.0),
                label: Some("band".to_string()),
            },
        ];

        assert!(view.apply_annotations(&annotations, 1, 1)?);
        assert!(!view.apply_annotations(&annotations, 1, 1)?);

        view.apply_core_view(full(), 1)?;
        view.resize(320, 200);
        assert!(!view.apply_annotations(&annotations, 1, 1)?);

        view.set_data(&dataset(&series), 2)?;
        assert!(view.apply_annotations(&annotations, 1, 2)?);
        assert!(!view.apply_annotations(&annotations, 1, 2)?);
        Ok(())
    }

    #[test]
    fn category_anchor_resolves_to_current_slot() {
        let categories = vec!["A".to_string(), "B".to_string()];
        assert_eq!(
            resolve_anchor(&Anchor::Category("B".to_string()), &categories, 1.0),
            Some(1.5)
        );

        let prepended = vec!["Z".to_string(), "A".to_string(), "B".to_string()];
        assert_eq!(
            resolve_anchor(&Anchor::Category("B".to_string()), &prepended, 1.0),
            Some(2.5)
        );
        assert_eq!(
            resolve_anchor(&Anchor::Category("missing".to_string()), &prepended, 1.0),
            None
        );
    }

    #[test]
    fn timestamp_anchors_scale_to_plot_milliseconds() {
        assert_eq!(
            resolve_anchor(&Anchor::Timestamp(5), &[], 1000.0),
            Some(5000.0)
        );
        assert_eq!(
            resolve_anchor(&Anchor::Continuous(1.5), &[], 1.0),
            Some(1.5)
        );
    }

    #[test]
    fn annotations_use_solid_annotation_style() {
        let view = PlotView::new();
        assert_eq!(
            view.plot().theme().background,
            crate::theme::GRUVBOX_DARK.canvas
        );
        let rule = view
            .rule_for(&Annotation::HorizontalLine {
                y: 1.0,
                axis: YAxis::Right,
                label: Some("entry".to_string()),
            })
            .expect("horizontal rule");
        assert_eq!(rule.color, Some(crate::theme::GRUVBOX_DARK.annotation));
        assert_eq!(rule.line_style, LineDash::Solid);
        assert_eq!(rule.line_width, Css(1.0));
        assert!(rule.label_bg);
        assert_eq!(rule.label_place, RuleLabelPlace::Inside);
    }

    #[test]
    fn annotation_labels_are_drawn_inside_the_plot() -> TestResult {
        use ferrochart_core::testing::MonoMeasurer;

        let series = numeric_series();
        let mut view = PlotView::new();
        view.resize(400, 240);
        view.set_data(&dataset(&series), 1)?;
        view.apply_core_view(full(), 1)?;
        let annotations = [
            Annotation::VerticalLine {
                x: Anchor::Continuous(20.0),
                label: Some("vline".to_string()),
            },
            Annotation::HorizontalLine {
                y: 0.5,
                axis: YAxis::Right,
                label: Some("hline".to_string()),
            },
            Annotation::Zone {
                x1: Anchor::Continuous(30.0),
                x2: Anchor::Continuous(50.0),
                label: Some("zone".to_string()),
            },
        ];
        view.apply_annotations(&annotations, 1, 1)?;
        view.plot_mut().build_frame(0.0, &MonoMeasurer);

        let plot = view.plot();
        let area = plot.layout().plot;
        let frame = plot.frame();
        let find = |needle: &str| {
            frame
                .pools
                .text_runs
                .iter()
                .find(|run| frame.pools.text.get(run.text.range()) == Some(needle))
        };
        let vline = find("vline").expect("vertical rule label").pos;
        let hline = find("hline").expect("horizontal rule label").pos;
        let zone_run = find("zone").expect("zone label");
        let zone = zone_run.pos;
        assert!(zone_run.bg.is_none(), "zone label must be text only");

        for p in [vline, hline, zone] {
            assert!(
                p.x >= area.x && p.x <= area.right() && p.y >= area.y && p.y <= area.bottom(),
                "label outside the plot: {p:?} in {area:?}"
            );
        }
        // Vertical rule labels at the bottom, horizontal at the right, zone at
        // the top: the graph side of each axis, not the axis gutter.
        assert!(vline.y > area.y + area.h * 0.5, "vline not at the bottom");
        assert!(hline.x > area.x + area.w * 0.5, "hline not at the right");
        assert!(zone.y < area.y + area.h * 0.5, "zone not at the top");
        Ok(())
    }

    #[test]
    fn zone_label_disappears_when_the_band_leaves_the_view() -> TestResult {
        use ferrochart_core::testing::MonoMeasurer;

        let series = numeric_series();
        let mut view = PlotView::new();
        view.resize(400, 240);
        view.set_data(&dataset(&series), 1)?;
        view.apply_core_view(full(), 1)?;
        let annotations = [
            Annotation::Zone {
                x1: Anchor::Continuous(-60.0),
                x2: Anchor::Continuous(-40.0),
                label: Some("off-left".to_string()),
            },
            Annotation::Zone {
                x1: Anchor::Continuous(100.0),
                x2: Anchor::Continuous(120.0),
                label: Some("off-right".to_string()),
            },
            Annotation::Zone {
                x1: Anchor::Continuous(-10.0),
                x2: Anchor::Continuous(10.0),
                label: Some("partial".to_string()),
            },
        ];
        view.apply_annotations(&annotations, 1, 1)?;
        view.plot_mut().build_frame(0.0, &MonoMeasurer);

        let frame = view.plot().frame();
        let has = |needle: &str| {
            frame
                .pools
                .text_runs
                .iter()
                .any(|run| frame.pools.text.get(run.text.range()) == Some(needle))
        };
        assert!(!has("off-left"), "off-view left zone label leaked");
        assert!(!has("off-right"), "off-view right zone label leaked");
        assert!(has("partial"), "partially visible zone label missing");
        Ok(())
    }
}
