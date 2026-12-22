// SPDX-FileCopyrightText: FerroChart contributors
// SPDX-FileCopyrightText: 2026 Paul Bunch (modifications)
// SPDX-License-Identifier: Apache-2.0
//
// Modified from FerroChart 0.6.0.
// Inside rule labels do not reserve axis width and do not hide tick labels.
// The axis line follows `line_visible`, while ticks and labels follow `visible`.
// `axis_auto` exposes the existing automatic/manual axis state to the host.
// `PlotOptions::padding` / `Plot::padding` / `Plot::set_padding` use the core `Padding` to inset the plot and axes.
// Crosshair modes, style, labels and dot reuse the core crosshair types.
// The crosshair cursor and magnet radius are independent options; labels-only style, date-time labels and both Y labels are supported.
// See the top-level NOTICE and REUSE.toml for full upstream attribution.

//! The `Plot` object: options, public API, layout and frame building.
//!

use ferrochart_core::appearance::{CrosshairStyle, Padding};
use ferrochart_core::drawing::{FrameBuilder, Label};
use ferrochart_core::error::{Error, Result};
use ferrochart_core::frame::{
    DrawCmd, FontId, FontStyleRef, Frame, IconInst, Invalidation, LabelBg, LayerId, LineDash,
    Reveal, StrokeStyle, TextAlign,
};
use ferrochart_core::geom::{Css, PointPx, Px, RectPx, SizeCss, SizePx};
use ferrochart_core::interaction::CrosshairMode;
use ferrochart_core::text::{StackStr, TextMeasurer, text_width};
use ferrochart_core::theme::Theme;
use ferrochart_core::time_scale::{TickWeight, format_crosshair_time};

use crate::axis::{
    Axis, AxisFormat, AxisId, AxisKind, AxisOptions, AxisRange, TickLabel, number_format,
};
use crate::color::palette;
use crate::draw::{self, Ctx, Geometry, Scratch};
use crate::interact::{Interaction, PlotEvent};
use crate::mark::{
    LabelId, LabelOptions, MarkData, MarkEntry, MarkId, MarkKind, MarkOptions, MarkPoint, RuleId,
    RuleLabelPlace, RuleOptions, validate, validate_categories,
};

/// The [`Geometry`] of a plot from disjoint field borrows (a `&self`
/// method would borrow the whole plot while the frame is written).
macro_rules! geometry {
    ($p:expr) => {
        Geometry {
            x: &$p.x,
            left: &$p.left,
            right: &$p.right,
            plot: $p.layout.plot,
            dpr: $p.dpr,
            theme: &$p.theme,
            cursor_radius: $p.cursor_radius_css,
            touch_slop: if $p.input.touch {
                crate::interact::TOUCH_SLOP_CSS
            } else {
                0.0
            },
        }
    };
}
pub(crate) use geometry;

/// Options of a [`Plot`].
#[derive(Clone, Debug, PartialEq)]
pub struct PlotOptions {
    /// Colors and sizes.
    pub theme: Theme,
    /// Extra fonts (TTF/OTF) for the host's text engine, as for charts.
    pub fonts: Vec<Vec<u8>>,
    /// The horizontal axis.
    pub x: AxisOptions,
    /// The left axis (hidden by default).
    pub left: AxisOptions,
    /// The right axis.
    pub right: AxisOptions,
    /// Empty space around the plot area, in CSS px.
    pub padding: Padding,
    /// The hovered element is highlighted.
    pub hover_highlight: bool,
    /// Crosshair behavior: hidden, follows the pointer, or snaps to the
    /// nearest drawn element.
    pub crosshair_mode: CrosshairMode,
    /// What the crosshair draws: lines, labels and dot.
    pub crosshair_style: CrosshairStyle,
    /// The cursor is a crosshair over the plot when no element is hovered.
    pub cursor_crosshair: bool,
    /// Point proximity and magnet snapping radius, in CSS px.
    pub cursor_radius_css: f32,
}

impl Default for PlotOptions {
    fn default() -> Self {
        Self {
            theme: Theme::light(),
            fonts: Vec::new(),
            x: AxisOptions::linear(),
            left: AxisOptions::linear().hidden(),
            right: AxisOptions::linear(),
            padding: Padding::default(),
            hover_highlight: true,
            crosshair_mode: CrosshairMode::Hidden,
            crosshair_style: CrosshairStyle::default(),
            cursor_crosshair: false,
            cursor_radius_css: 6.0,
        }
    }
}

/// Rectangles of the last layout, in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlotLayout {
    /// The plot area.
    pub plot: RectPx,
    /// The x axis below the plot.
    pub x_axis: RectPx,
    /// The left axis.
    pub left_axis: RectPx,
    /// The right axis.
    pub right_axis: RectPx,
}

/// A chart on numeric, logarithmic, category or date axes.
///
/// ```
/// use ferrochart_core::geom::SizeCss;
/// use ferrochart_core::testing::MonoMeasurer;
/// use ferrochart_plot::{MarkData, MarkKind, MarkOptions, Plot, PlotOptions};
///
/// let mut plot = Plot::new(PlotOptions::default());
/// plot.resize(SizeCss { w: 600.0, h: 400.0 }, 2.0);
/// let smile = plot.add_mark(MarkKind::Line, MarkOptions::default())?;
/// let strikes = vec![80.0, 90.0, 100.0, 110.0, 120.0];
/// plot.set_data(smile, MarkData::xy(strikes, vec![0.31, 0.26, 0.24, 0.25, 0.29]))?;
/// plot.build_frame(0.0, &MonoMeasurer);
/// assert!(!plot.frame().layers[1].cmds.is_empty());
/// # Ok::<(), ferrochart_core::Error>(())
/// ```
pub struct Plot {
    pub(crate) theme: Theme,
    pub(crate) padding: Padding,
    pub(crate) hover_highlight: bool,
    pub(crate) crosshair_mode: CrosshairMode,
    pub(crate) crosshair_style: CrosshairStyle,
    pub(crate) cursor_crosshair: bool,
    pub(crate) cursor_radius_css: f32,
    pub(crate) x: Axis,
    pub(crate) left: Axis,
    pub(crate) right: Axis,
    pub(crate) marks: Vec<MarkEntry>,
    next_mark: u32,
    rules: Vec<(RuleId, RuleOptions)>,
    next_rule: u32,
    labels: Vec<(LabelId, LabelOptions)>,
    next_label: u32,
    pub(crate) size: SizeCss,
    pub(crate) dpr: f32,
    frame: Frame,
    revisions: [u64; 3],
    pub(crate) invalidation: Invalidation,
    pub(crate) layout: PlotLayout,
    pub(crate) scratch: Scratch,
    pub(crate) events: Vec<PlotEvent>,
    pub(crate) input: Interaction,
    /// Scale of marks colored by value without their own scale.
    /// Stack membership or stacked data changed: stack extents need refreshing.
    stacks_dirty: bool,
    /// Gradual display; `None` draws everything.
    reveal: Option<Reveal>,
}

impl core::fmt::Debug for Plot {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Plot")
            .field("marks", &self.marks.len())
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl Plot {
    /// A plot with `options` and no marks.
    pub fn new(options: PlotOptions) -> Self {
        let mut frame = Frame::default();
        frame.reserve();
        Self {
            theme: options.theme,
            padding: options.padding,
            hover_highlight: options.hover_highlight,
            crosshair_mode: options.crosshair_mode,
            crosshair_style: options.crosshair_style,
            cursor_crosshair: options.cursor_crosshair,
            cursor_radius_css: options.cursor_radius_css,
            x: Axis::new(options.x, true),
            left: Axis::new(options.left, false),
            right: Axis::new(options.right, false),
            marks: Vec::new(),
            next_mark: 1,
            rules: Vec::new(),
            next_rule: 1,
            labels: Vec::new(),
            next_label: 1,
            size: SizeCss::default(),
            dpr: 1.0,
            frame,
            revisions: [0; 3],
            invalidation: Invalidation::Full,
            layout: PlotLayout::default(),
            scratch: Scratch::default(),
            events: Vec::with_capacity(16),
            input: Interaction::default(),
            stacks_dirty: false,
            reveal: None,
        }
    }

    /// Sets the size in CSS pixels and the device pixel ratio.
    pub fn resize(&mut self, size: SizeCss, dpr: f32) {
        let dpr = if dpr.is_finite() && dpr > 0.0 {
            dpr
        } else {
            1.0
        };
        let size = SizeCss {
            w: if size.w.is_finite() {
                size.w.max(0.0)
            } else {
                0.0
            },
            h: if size.h.is_finite() {
                size.h.max(0.0)
            } else {
                0.0
            },
        };
        #[allow(clippy::float_cmp)] // exact: unchanged values
        if size != self.size || dpr != self.dpr {
            self.size = size;
            self.dpr = dpr;
            self.invalidation = Invalidation::Full;
        }
    }

    /// Replaces the theme; marks without a color take their palette color
    /// from it.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        for (k, m) in self.marks.iter_mut().enumerate() {
            m.auto_color = palette(&self.theme, k);
        }
        self.invalidation = Invalidation::Full;
    }

    /// The theme.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Empty space around the plot area, in CSS px.
    pub fn padding(&self) -> Padding {
        self.padding
    }

    /// Sets the empty space around the plot area, in CSS px.
    pub fn set_padding(&mut self, padding: Padding) {
        if padding != self.padding {
            self.padding = padding;
            self.invalidation = Invalidation::Full;
        }
    }

    /// How the crosshair behaves.
    pub fn crosshair_mode(&self) -> CrosshairMode {
        self.crosshair_mode
    }

    /// Sets how the crosshair behaves.
    pub fn set_crosshair_mode(&mut self, mode: CrosshairMode) {
        if mode != self.crosshair_mode {
            self.crosshair_mode = mode;
            self.invalidation = self.invalidation.max(Invalidation::Cursor);
        }
    }

    /// What the crosshair draws.
    pub fn crosshair_style(&self) -> CrosshairStyle {
        self.crosshair_style
    }

    /// Sets what the crosshair draws.
    pub fn set_crosshair_style(&mut self, style: CrosshairStyle) {
        if style != self.crosshair_style {
            self.crosshair_style = style;
            self.invalidation = self.invalidation.max(Invalidation::Cursor);
        }
    }

    /// Whether the hovered element is highlighted.
    pub fn hover_highlight(&self) -> bool {
        self.hover_highlight
    }

    /// Sets whether the hovered element is highlighted.
    pub fn set_hover_highlight(&mut self, on: bool) {
        if on != self.hover_highlight {
            self.hover_highlight = on;
            self.invalidation = self.invalidation.max(Invalidation::Cursor);
        }
    }

    /// Whether the cursor is a crosshair over the plot when no element is
    /// hovered.
    pub fn cursor_crosshair(&self) -> bool {
        self.cursor_crosshair
    }

    /// Sets whether the cursor is a crosshair over the plot.
    pub fn set_cursor_crosshair(&mut self, on: bool) {
        if on != self.cursor_crosshair {
            self.cursor_crosshair = on;
            self.invalidation = self.invalidation.max(Invalidation::Cursor);
        }
    }

    /// Point proximity and magnet snapping radius, in CSS px.
    pub fn cursor_radius(&self) -> f32 {
        self.cursor_radius_css
    }

    /// Sets the point proximity and magnet snapping radius, in CSS px;
    /// non-positive or NaN values are ignored.
    pub fn set_cursor_radius(&mut self, radius: f32) {
        if radius.is_nan() || radius <= 0.0 {
            return;
        }
        if radius.to_bits() != self.cursor_radius_css.to_bits() {
            self.cursor_radius_css = radius;
            self.invalidation = self.invalidation.max(Invalidation::Cursor);
        }
    }

    /// Gradual display: marks, rules and labels are clipped to
    /// the left `round(progress × width)` of the plot area; axes and grid
    /// are whole. Rule labels and the hover wait until progress reaches 1,
    /// and an optional pen line is drawn at the cut. The host advances the
    /// progress each frame; `None` (the default) draws everything.
    ///
    /// ```
    /// use ferrochart_core::frame::Reveal;
    /// use ferrochart_plot::{Plot, PlotOptions};
    ///
    /// let mut plot = Plot::new(PlotOptions::default());
    /// plot.set_reveal(Some(Reveal { progress: 0.25, pen: None }));
    /// assert_eq!(plot.reveal().map(|r| r.progress), Some(0.25));
    /// plot.set_reveal(None);
    /// ```
    pub fn set_reveal(&mut self, reveal: Option<Reveal>) {
        if reveal != self.reveal {
            self.reveal = reveal;
            self.invalidation = self.invalidation.max(Invalidation::Light);
        }
    }

    /// The gradual display set by [`Plot::set_reveal`].
    pub fn reveal(&self) -> Option<Reveal> {
        self.reveal
    }

    /// The reveal is in progress (not finished).
    fn revealing(&self) -> bool {
        self.reveal.is_some_and(|r| !r.is_done())
    }

    pub(crate) fn axis_ref(&self, id: AxisId) -> &Axis {
        match id {
            AxisId::X => &self.x,
            AxisId::Left => &self.left,
            AxisId::Right => &self.right,
        }
    }

    pub(crate) fn axis_mut(&mut self, id: AxisId) -> &mut Axis {
        match id {
            AxisId::X => &mut self.x,
            AxisId::Left => &mut self.left,
            AxisId::Right => &mut self.right,
        }
    }

    /// The options of axis `id`.
    pub fn axis(&self, id: AxisId) -> &AxisOptions {
        &self.axis_ref(id).opts
    }

    /// Replaces the options of axis `id`; the view goes back to the
    /// configured range.
    ///
    /// # Errors
    ///
    /// `InvalidArgument` for a fixed range that is not finite and increasing,
    /// or not positive on a log axis.
    pub fn set_axis(&mut self, id: AxisId, options: AxisOptions) -> Result<()> {
        if let AxisRange::Fixed(a, b) = options.range {
            if !(a.is_finite() && b.is_finite() && (a < b || b < a)) {
                return Err(Error::InvalidArgument(
                    "a fixed range needs two finite, different values",
                ));
            }
            if options.kind == AxisKind::Log && (a <= 0.0 || b <= 0.0) {
                return Err(Error::InvalidArgument("a log axis needs a positive range"));
            }
        }
        self.axis_mut(id).set_options(options);
        self.stacks_dirty = true;
        self.invalidation = Invalidation::Full;
        Ok(())
    }

    /// Sets the category labels of axis `id` (category `k` is `labels[k]`).
    ///
    /// # Errors
    ///
    /// `InvalidArgument` for more than 1 000 000 categories.
    pub fn set_categories(&mut self, id: AxisId, labels: &[&str]) -> Result<()> {
        if labels.len() > 1_000_000 {
            return Err(Error::InvalidArgument("too many categories"));
        }
        self.axis_mut(id).set_categories(labels);
        self.invalidation = Invalidation::Full;
        Ok(())
    }

    /// The category labels of axis `id`.
    pub fn categories(&self, id: AxisId) -> &[String] {
        &self.axis_ref(id).categories
    }

    fn check_y_axis(id: AxisId) -> Result<()> {
        if id == AxisId::X {
            return Err(Error::InvalidArgument("y_axis must be Left or Right"));
        }
        Ok(())
    }

    /// Adds a mark of `kind`.
    ///
    /// # Errors
    ///
    /// `InvalidArgument` if `options.y_axis` is `X`; `OutOfMemory`.
    pub fn add_mark(&mut self, kind: MarkKind, options: MarkOptions) -> Result<MarkId> {
        Self::check_y_axis(options.y_axis)?;
        let id = MarkId(self.next_mark);
        self.next_mark = self.next_mark.checked_add(1).ok_or(Error::OutOfMemory)?;
        self.marks.try_reserve(1).map_err(|_| Error::OutOfMemory)?;
        let color = palette(&self.theme, self.marks.len());
        self.marks.push(MarkEntry::new(id, kind, options, color));
        self.stacks_dirty = true;
        self.invalidation = Invalidation::Full;
        Ok(id)
    }

    fn entry(&self, id: MarkId) -> Result<&MarkEntry> {
        self.marks
            .iter()
            .find(|m| m.id == id)
            .ok_or(Error::UnknownId)
    }

    fn entry_mut(&mut self, id: MarkId) -> Result<&mut MarkEntry> {
        self.marks
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(Error::UnknownId)
    }

    /// The kind of mark `id`.
    pub fn mark_kind(&self, id: MarkId) -> Option<MarkKind> {
        self.entry(id).ok().map(|m| m.kind)
    }

    /// The options of mark `id`.
    pub fn mark_options(&self, id: MarkId) -> Option<&MarkOptions> {
        self.entry(id).ok().map(|m| &m.opts)
    }

    /// The data of mark `id`.
    pub fn mark_data(&self, id: MarkId) -> Option<&MarkData> {
        self.entry(id).ok().map(|m| &m.data)
    }

    /// Replaces the options of mark `id`.
    ///
    /// # Errors
    ///
    /// `UnknownId`; `InvalidArgument` if `options.y_axis` is `X`.
    pub fn set_mark_options(&mut self, id: MarkId, options: MarkOptions) -> Result<()> {
        Self::check_y_axis(options.y_axis)?;
        let m = self.entry_mut(id)?;
        m.opts = options;
        m.refresh_full();
        self.stacks_dirty = true;
        self.invalidation = Invalidation::Full;
        Ok(())
    }

    fn check_data(&self, m: &MarkEntry, d: &MarkData) -> Result<()> {
        validate(m.kind, d)?;
        let cat_x = self.x.opts.kind == AxisKind::Category;
        let cat_y = self.axis_ref(m.opts.y_axis).opts.kind == AxisKind::Category;
        if cat_x && !(m.horizontal()) {
            validate_categories(&d.x)?;
        }
        if cat_y && (m.horizontal() || m.kind == MarkKind::Cells) {
            validate_categories(&d.y)?;
        }
        if m.kind == MarkKind::Waterfall {
            let cats = if m.horizontal() { &d.y } else { &d.x };
            validate_categories(cats)?;
        }
        Ok(())
    }

    /// Replaces the data of mark `id`.
    ///
    /// # Errors
    ///
    /// `UnknownId`; `InvalidArgument` for columns of different lengths,
    /// non-finite x, or category columns that are not whole numbers from 0.
    /// The mark keeps its data on error.
    pub fn set_data(&mut self, id: MarkId, data: MarkData) -> Result<()> {
        self.check_data(self.entry(id)?, &data)?;
        let m = self.entry_mut(id)?;
        m.data = data;
        m.refresh_full();
        self.stacks_dirty = true;
        self.invalidation = Invalidation::Full;
        Ok(())
    }

    /// Appends `data` to mark `id`. Columns present in the mark must be
    /// present in `data` and the other way round.
    ///
    /// # Errors
    ///
    /// As [`set_data`](Self::set_data), and `InvalidArgument` when the
    /// optional columns do not match the mark's.
    pub fn append(&mut self, id: MarkId, data: MarkData) -> Result<()> {
        self.check_data(self.entry(id)?, &data)?;
        let m = self.entry_mut(id)?;
        let d = &mut m.data;
        let same = d.y0.is_some() == data.y0.is_some()
            && d.value.is_some() == data.value.is_some()
            && d.size.is_some() == data.size.is_some()
            && d.color.is_some() == data.color.is_some()
            && d.step.is_some() == data.step.is_some()
            && d.label.is_some() == data.label.is_some();
        if !same && !d.is_empty() {
            return Err(Error::InvalidArgument(
                "appended data must have the mark's columns",
            ));
        }
        if d.is_empty() {
            *d = data;
        } else {
            fn ext<T: Clone>(a: &mut Option<Vec<T>>, b: Option<Vec<T>>) {
                if let (Some(a), Some(b)) = (a.as_mut(), b) {
                    a.extend(b);
                }
            }
            d.x.extend_from_slice(&data.x);
            d.y.extend_from_slice(&data.y);
            ext(&mut d.y0, data.y0);
            ext(&mut d.value, data.value);
            ext(&mut d.size, data.size);
            ext(&mut d.color, data.color);
            ext(&mut d.step, data.step);
            ext(&mut d.label, data.label);
        }
        m.refresh_full();
        self.stacks_dirty = true;
        self.invalidation = Invalidation::Full;
        Ok(())
    }

    /// Replaces the last point of mark `id` (a live value, e.g. a depth
    /// update). Optional columns the mark has take the point's fields.
    ///
    /// No allocation, O(1): extents combine those of the other points
    /// with the new one; the cell size
    /// and the color-scale domain keep their values from the last
    /// `set_data`/`append`.
    ///
    /// # Errors
    ///
    /// `UnknownId`; `InvalidArgument` if the mark has no data or `x` is not
    /// finite.
    pub fn update_last(&mut self, id: MarkId, point: MarkPoint) -> Result<()> {
        let m = self.entry_mut(id)?;
        let n = m.data.len();
        if n == 0 {
            return Err(Error::InvalidArgument("the mark has no data"));
        }
        if !point.x.is_finite() {
            return Err(Error::InvalidArgument("x must be finite"));
        }
        let i = n - 1;
        let d = &mut m.data;
        d.x[i] = point.x;
        d.y[i] = point.y;
        if let Some(c) = d.y0.as_mut() {
            c[i] = point.y0;
        }
        if let Some(c) = d.value.as_mut() {
            c[i] = point.value;
        }
        if let Some(c) = d.size.as_mut() {
            c[i] = point.size;
        }
        if let Some(c) = d.color.as_mut() {
            c[i] = point.color;
        }
        m.refresh_last();
        let stacked = m.opts.stack.is_some();
        self.stacks_dirty |= stacked;
        self.invalidation = self.invalidation.max(Invalidation::Data);
        Ok(())
    }

    /// Removes mark `id`.
    ///
    /// # Errors
    ///
    /// `UnknownId`.
    pub fn remove_mark(&mut self, id: MarkId) -> Result<()> {
        let k = self
            .marks
            .iter()
            .position(|m| m.id == id)
            .ok_or(Error::UnknownId)?;
        self.marks.remove(k);
        self.stacks_dirty = true;
        self.invalidation = Invalidation::Full;
        Ok(())
    }

    /// Ids of all marks, in drawing order.
    pub fn marks(&self) -> impl Iterator<Item = MarkId> + '_ {
        self.marks.iter().map(|m| m.id)
    }

    /// Adds a rule.
    ///
    /// # Errors
    ///
    /// `InvalidArgument` for a non-finite value; `OutOfMemory`.
    pub fn add_rule(&mut self, rule: RuleOptions) -> Result<RuleId> {
        check_rule(&rule)?;
        let id = RuleId(self.next_rule);
        self.next_rule = self.next_rule.checked_add(1).ok_or(Error::OutOfMemory)?;
        self.rules.try_reserve(1).map_err(|_| Error::OutOfMemory)?;
        self.rules.push((id, rule));
        self.invalidation = Invalidation::Full;
        Ok(id)
    }

    /// Replaces rule `id`.
    ///
    /// # Errors
    ///
    /// `UnknownId`; `InvalidArgument` as for [`add_rule`](Self::add_rule).
    pub fn update_rule(&mut self, id: RuleId, rule: RuleOptions) -> Result<()> {
        check_rule(&rule)?;
        let r = self
            .rules
            .iter_mut()
            .find(|r| r.0 == id)
            .ok_or(Error::UnknownId)?;
        r.1 = rule;
        self.invalidation = Invalidation::Full;
        Ok(())
    }

    /// Removes rule `id`.
    ///
    /// # Errors
    ///
    /// `UnknownId`.
    pub fn remove_rule(&mut self, id: RuleId) -> Result<()> {
        let k = self
            .rules
            .iter()
            .position(|r| r.0 == id)
            .ok_or(Error::UnknownId)?;
        self.rules.remove(k);
        self.invalidation = Invalidation::Full;
        Ok(())
    }

    /// Adds a label.
    ///
    /// # Errors
    ///
    /// `InvalidArgument` for non-finite coordinates or `y_axis == X`;
    /// `OutOfMemory`.
    pub fn add_label(&mut self, label: LabelOptions) -> Result<LabelId> {
        Self::check_y_axis(label.y_axis)?;
        if !(label.x.is_finite() && label.y.is_finite()) {
            return Err(Error::InvalidArgument("label coordinates must be finite"));
        }
        let id = LabelId(self.next_label);
        self.next_label = self.next_label.checked_add(1).ok_or(Error::OutOfMemory)?;
        self.labels.try_reserve(1).map_err(|_| Error::OutOfMemory)?;
        self.labels.push((id, label));
        self.invalidation = Invalidation::Full;
        Ok(id)
    }

    /// Removes label `id`.
    ///
    /// # Errors
    ///
    /// `UnknownId`.
    pub fn remove_label(&mut self, id: LabelId) -> Result<()> {
        let k = self
            .labels
            .iter()
            .position(|l| l.0 == id)
            .ok_or(Error::UnknownId)?;
        self.labels.remove(k);
        self.invalidation = Invalidation::Full;
        Ok(())
    }

    /// Every axis back to its configured range (automatic ranges follow the
    /// data again).
    pub fn fit(&mut self) {
        for id in [AxisId::X, AxisId::Left, AxisId::Right] {
            self.axis_mut(id).reset_range();
        }
        self.input.kinetic = None;
        self.view_changed();
    }

    /// Axis `id` back to its configured range (an automatic range follows the
    /// data again); the other axes keep their view.
    pub fn fit_axis(&mut self, id: AxisId) {
        self.axis_mut(id).reset_range();
        self.input.kinetic = None;
        self.view_changed();
    }

    /// Shows values `lo..hi` on axis `id` (category units on a category
    /// axis); the axis stops following the data until [`fit`](Self::fit).
    /// No `ViewChanged` event: that reports changes made by the user (a host
    /// copying a chart's range every frame would otherwise hear its own
    /// updates).
    ///
    /// # Errors
    ///
    /// `InvalidArgument` for non-finite or equal values, or a non-positive
    /// range on a log axis.
    pub fn set_view(&mut self, id: AxisId, lo: f64, hi: f64) -> Result<()> {
        if !(lo.is_finite() && hi.is_finite() && (lo < hi || hi < lo)) {
            return Err(Error::InvalidArgument(
                "the view needs two finite, different values",
            ));
        }
        let a = self.axis_mut(id);
        if a.opts.kind == AxisKind::Log && (lo <= 0.0 || hi <= 0.0) {
            return Err(Error::InvalidArgument("a log axis needs a positive range"));
        }
        a.view = (lo.min(hi), lo.max(hi));
        a.auto = false;
        self.invalidation = self.invalidation.max(Invalidation::Light);
        Ok(())
    }

    /// Whether axis `id` still follows its automatic range instead of a view
    /// set by the user or the host.
    #[must_use]
    pub fn axis_auto(&self, id: AxisId) -> bool {
        self.axis_ref(id).auto
    }

    /// The current range of axis `id`, as of the last frame for automatic
    /// ranges.
    pub fn view(&self, id: AxisId) -> (f64, f64) {
        self.axis_ref(id).view
    }

    /// Pixel position of value `v` on axis `id` in the last layout (x for
    /// the x axis, y otherwise); `None` before the first frame or for values
    /// without a position (≤ 0 on a log axis).
    pub fn value_to_px(&self, id: AxisId, v: f64) -> Option<Px> {
        let a = self.axis_ref(id);
        if a.len <= 0.0 {
            return None;
        }
        let p = a.to_px(v);
        p.is_finite().then_some(Px(p as f32))
    }

    /// Value at pixel position `p` on axis `id` in the last layout.
    pub fn px_to_value(&self, id: AxisId, p: Px) -> Option<f64> {
        let a = self.axis_ref(id);
        if a.len <= 0.0 {
            return None;
        }
        let v = a.value_at(f64::from(p.0));
        v.is_finite().then_some(v)
    }

    /// The last built layout.
    pub fn layout(&self) -> PlotLayout {
        self.layout
    }

    /// What needs redrawing (kinetic panning keeps asking for frames).
    pub fn needs_redraw(&self) -> Invalidation {
        if self.input.kinetic.is_some() {
            self.invalidation.max(Invalidation::Light)
        } else {
            self.invalidation
        }
    }

    /// The frame of the last [`build_frame`](Self::build_frame).
    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// Events since the last call.
    pub fn drain_events(&mut self) -> impl Iterator<Item = PlotEvent> + '_ {
        self.events.drain(..)
    }

    /// Extents of the running sums of stacked bars and areas (positive and
    /// negative values apart for bars), by data index. No allocation once
    /// the scratch sums are as long as the longest stacked mark.
    fn refresh_stacks(&mut self) {
        if !self.stacks_dirty {
            return;
        }
        self.stacks_dirty = false;
        for m in &mut self.marks {
            m.stack_ext = None;
        }
        for k in 0..self.marks.len() {
            let (kind, Some(stack)) = (self.marks[k].kind, self.marks[k].opts.stack) else {
                continue;
            };
            let member =
                |m: &MarkEntry| m.kind == kind && m.opts.stack == Some(stack) && m.opts.visible;
            if !matches!(kind, MarkKind::Bars | MarkKind::Area)
                || !member(&self.marks[k])
                || self.marks[..k].iter().any(member)
            {
                continue;
            }
            let s = &mut self.scratch;
            s.pos.clear();
            s.neg.clear();
            let (mut lo, mut hi) = (0.0_f64, 0.0_f64);
            for m in self.marks[k..].iter().filter(|m| member(m)) {
                let vals = if m.horizontal() { &m.data.x } else { &m.data.y };
                if s.pos.len() < vals.len() {
                    s.pos.resize(vals.len(), 0.0);
                    s.neg.resize(vals.len(), 0.0);
                }
                for (i, &v) in vals.iter().enumerate() {
                    if !v.is_finite() {
                        continue;
                    }
                    if v >= 0.0 || kind == MarkKind::Area {
                        s.pos[i] += v;
                        hi = hi.max(s.pos[i]);
                        lo = lo.min(s.pos[i]);
                    } else {
                        s.neg[i] += v;
                        lo = lo.min(s.neg[i]);
                    }
                }
            }
            for m in self.marks[k..].iter_mut().filter(|m| member(m)) {
                m.stack_ext = Some((lo, hi));
            }
        }
    }

    /// Automatic ranges from the marks.
    fn apply_auto_ranges(&mut self) {
        let mut ext = [None, None, None];
        let mut cats = [0_usize; 3];
        let mut anchored = [false; 3];
        for m in self.marks.iter().filter(|m| m.opts.visible) {
            let y = if m.opts.y_axis == AxisId::Left { 1 } else { 2 };
            let (mut ex, mut ey) = (m.ext_x, m.ext_y);
            if let Some(st) = m.stack_ext {
                if m.horizontal() {
                    ex = Some(st);
                } else {
                    ey = Some(st);
                }
            }
            ext[0] = crate::mark::merge(ext[0], ex);
            ext[y] = crate::mark::merge(ext[y], ey);
            cats[0] = cats[0].max(m.cat_x);
            cats[y] = cats[y].max(m.cat_y);
            if m.anchored() {
                anchored[if m.horizontal() { 0 } else { y }] = true;
            }
        }
        for (k, id) in [AxisId::X, AxisId::Left, AxisId::Right]
            .into_iter()
            .enumerate()
        {
            let a = self.axis_mut(id);
            let n = a.category_count(cats[k]);
            a.apply_auto(ext[k], n, anchored[k]);
        }
    }

    /// Builds the frame. `now_ms` drives kinetic panning (the clock of the
    /// input events' `time_ms`). Every layer is rebuilt; only the revisions
    /// of layers whose content changed are bumped (`Cursor` bumps only the
    /// overlay). The hovered element is hit-tested again in the new layout.
    pub fn build_frame(&mut self, now_ms: f64, text: &dyn TextMeasurer) {
        self.step_kinetic(now_ms);
        self.refresh_stacks();
        let inv = self.needs_redraw();
        if inv >= Invalidation::Light {
            self.revisions[LayerId::Background as usize] += 1;
            self.revisions[LayerId::Main as usize] += 1;
        }
        if inv >= Invalidation::Cursor {
            self.revisions[LayerId::Overlay as usize] += 1;
        }
        let size = SizePx {
            w: (self.size.w * self.dpr).round(),
            h: (self.size.h * self.dpr).round(),
        };
        self.frame.begin(size, self.theme.background, inv);
        for (layer, rev) in self.frame.layers.iter_mut().zip(self.revisions) {
            layer.revision = rev;
        }
        self.invalidation = Invalidation::None;
        if size.w <= 0.0 || size.h <= 0.0 {
            return;
        }
        let font = FontStyleRef {
            font: FontId(0),
            size: self.theme.font_size.to_px(self.dpr).0,
        };
        let line_h = text.line_height(font);
        let pad = self.theme.axis_padding.to_px(self.dpr).0.round();
        self.apply_auto_ranges();
        self.layout_axes(text, font, line_h, pad, size);
        self.emit_grid();
        // Axes first: rule labels drawn with the marks cover tick labels.
        self.emit_axes(text, font, line_h, pad);
        self.emit_marks(text, font, line_h, pad);
        // Geometry moved (pan, zoom, data): what is under the pointer may
        // have changed. Reported now; drawn in this frame's overlay.
        let before = self.invalidation;
        self.update_hover();
        self.invalidation = before;
        self.emit_overlay(text, font, line_h, pad);
        if let Some(r) = self.reveal {
            r.push_pen(
                &mut self.frame,
                LayerId::Overlay,
                self.layout.plot,
                self.dpr,
            );
        }
    }

    /// The crosshair and the hover highlight.
    fn emit_overlay(&mut self, text: &dyn TextMeasurer, font: FontStyleRef, line_h: f32, pad: f32) {
        if self.revealing() {
            return;
        }
        let mode = self.crosshair_mode;
        let style = self.crosshair_style;
        let hover = self.input.hover;
        let plot = self.layout.plot;
        let mut anchor: Option<PointPx> = None;
        let mut dot_color = None;
        if let Some(p) = self.input.pointer.filter(|p| plot.contains(*p)) {
            match mode {
                CrosshairMode::Hidden => {}
                CrosshairMode::Normal => anchor = Some(p),
                CrosshairMode::Magnet => {
                    if let Some((hit, _)) = self.snap_shape(p) {
                        let a = PointPx {
                            x: hit.pos.x * self.dpr,
                            y: hit.pos.y * self.dpr,
                        };
                        anchor = Some(a);
                        dot_color = self
                            .marks
                            .iter()
                            .find(|m| m.id == hit.mark)
                            .map(|m| m.point_color(hit.index));
                    } else {
                        anchor = Some(p);
                    }
                }
            }
        }
        let highlight = hover.filter(|_| self.hover_highlight);
        if anchor.is_none() && highlight.is_none() {
            return;
        }
        let ctx = Ctx {
            geo: geometry!(self),
            font,
            line_h,
            pad,
            text,
        };
        self.frame
            .push_cmd(LayerId::Overlay, DrawCmd::PushClip(plot));
        {
            let mut b = FrameBuilder::new(&mut self.frame, LayerId::Overlay);
            if let Some(a) = anchor {
                let x = a.x.floor() + 0.5;
                let y = a.y.floor() + 0.5;
                let stroke = StrokeStyle {
                    width: Px(1.0),
                    color: self.theme.crosshair,
                    dash: LineDash::Dashed,
                };
                if style.vertical {
                    b.line(
                        PointPx { x, y: plot.y },
                        PointPx {
                            x,
                            y: plot.bottom(),
                        },
                        stroke,
                    );
                }
                if style.horizontal {
                    b.line(
                        PointPx { x: plot.x, y },
                        PointPx { x: plot.right(), y },
                        stroke,
                    );
                }
                if let Some(dot) = style.dot {
                    let d = (2.0 * dot.radius.to_px(self.dpr).0).round().max(2.0);
                    let ring = self.dpr.round().max(1.0);
                    let color = dot.color.or(dot_color).unwrap_or(self.theme.crosshair);
                    let pos = PointPx {
                        x: x.round(),
                        y: y.round(),
                    };
                    for (size, c) in [(d + 2.0 * ring, self.theme.background), (d, color)] {
                        b.icon(IconInst {
                            pos,
                            size: Px(size),
                            icon: ferrochart_core::transform_helpers::ICON_CIRCLE,
                            color: c,
                            ..Default::default()
                        });
                    }
                }
            }
            if let Some((hit, shape)) = highlight
                && let Some(m) = self.marks.iter().find(|m| m.id == hit.mark)
            {
                draw::highlight(&ctx, m, hit.index, shape, &mut b);
            }
        }
        self.frame.push_cmd(LayerId::Overlay, DrawCmd::PopClip);
        if !style.labels {
            return;
        }
        let Some(a) = anchor else {
            return;
        };
        let bg = Some(LabelBg {
            color: self.theme.crosshair_label_bg,
            padding: Px((pad * 0.5).round()),
        });
        let color = self.theme.crosshair_label_text;
        let mut b = FrameBuilder::new(&mut self.frame, LayerId::Overlay);
        if self.x.opts.visible {
            let value = self.x.value_at(f64::from(a.x));
            let mut s = StackStr::<64>::new();
            let t = crosshair_label(&self.x, value, &mut s);
            b.text(
                PointPx {
                    x: a.x.round(),
                    y: plot.bottom() + pad + line_h * 0.5,
                },
                t,
                Label {
                    font,
                    color,
                    align: TextAlign::Center,
                    bg,
                },
            );
        }
        for (axis, x, align) in [
            (&self.right, plot.right() + pad, TextAlign::Left),
            (&self.left, plot.x - pad, TextAlign::Right),
        ] {
            if !axis.opts.visible {
                continue;
            }
            let value = axis.value_at(f64::from(a.y));
            let mut s = StackStr::<64>::new();
            let t = crosshair_label(axis, value, &mut s);
            b.text(
                PointPx { x, y: a.y.round() },
                t,
                Label {
                    font,
                    color,
                    align,
                    bg,
                },
            );
        }
    }

    fn layout_axes(
        &mut self,
        text: &dyn TextMeasurer,
        font: FontStyleRef,
        line_h: f32,
        pad: f32,
        size: SizePx,
    ) {
        let edge = |c: Css| c.to_px(self.dpr).0.max(0.0).round();
        let (inset_t, inset_r, inset_b, inset_l) = (
            edge(self.padding.top),
            edge(self.padding.right),
            edge(self.padding.bottom),
            edge(self.padding.left),
        );
        let origin_x = f64::from(inset_l);
        let origin_y = f64::from(inset_t);
        let w = (f64::from(size.w) - origin_x - f64::from(inset_r)).max(0.0);
        let h = (f64::from(size.h) - origin_y - f64::from(inset_b)).max(0.0);
        let (line, pad) = (f64::from(line_h), f64::from(pad));
        let xv = self.x.opts.visible;
        let x_h = if xv {
            pad + line
                + pad
                + if self.x.opts.title.is_some() {
                    line + pad
                } else {
                    0.0
                }
        } else {
            0.0
        };
        let titled = (self.left.opts.visible && self.left.opts.title.is_some())
            || (self.right.opts.visible && self.right.opts.title.is_some());
        let top = if titled {
            (pad + line + pad).round()
        } else {
            0.0
        };
        let plot_h = (h - top - x_h).max(0.0).round();
        // A hidden axis reserves no gutter: the plot starts at the frame edge.
        let mut widths = [0.0, 0.0];
        let ncat = [
            self.category_count(AxisId::X),
            self.category_count(AxisId::Left),
            self.category_count(AxisId::Right),
        ];
        let dpr = self.dpr;
        // Axis labels are written on the axis too: it is as wide as the
        // widest of them, whether or not the rule is in view, so the axis
        // does not jump while panning. A label background reaches half a pad
        // past the text, inside the pad on each side of the axis. Inside
        // labels live in the plot and reserve no gutter.
        let mut rule_w = [0.0f32; 2];
        for (_, r) in &self.rules {
            if r.label_place == RuleLabelPlace::Inside {
                continue;
            }
            let Some(t) = r.label.as_deref().filter(|t| !t.is_empty()) else {
                continue;
            };
            let k = match r.axis {
                AxisId::Left => 0,
                AxisId::Right => 1,
                AxisId::X => continue,
            };
            rule_w[k] = rule_w[k].max(text_width(text, t, font));
        }
        for (k, id) in [AxisId::Left, AxisId::Right].into_iter().enumerate() {
            let a = self.axis_mut(id);
            a.start = origin_y + top;
            a.len = plot_h;
            a.limit_category_span(ncat[k + 1], dpr);
            a.layout_ticks(line * 2.5);
            if a.opts.visible {
                let label_w = if a.opts.kind == AxisKind::Category {
                    a.category_label_widths(text, font)
                } else {
                    a.widest_tick(text, font)
                };
                let label_w = label_w.max(rule_w[k]);
                widths[k] = (f64::from(label_w) + 2.0 * pad).ceil().min(w * 0.4);
            }
        }
        let plot_x = widths[0];
        let plot_w = (w - widths[0] - widths[1]).max(0.0);
        self.x.start = origin_x + plot_x;
        self.x.len = plot_w;
        // Tick spacing on x: the widest label of the range ends plus a gap.
        let spacing = match (self.x.opts.kind, self.x.opts.format) {
            (_, AxisFormat::Date { .. }) => text_width(text, "00:00:00", font) + 3.0 * line_h,
            (AxisKind::Category, _) => 0.0,
            (_, fmt) => {
                let (lo, hi) = self.x.view;
                let nf = number_format(fmt, lo, hi);
                let mut wmax: f32 = 0.0;
                for v in [lo, hi, lo.midpoint(hi)] {
                    let mut s = StackStr::<64>::new();
                    nf.write(&mut s, v);
                    wmax = wmax.max(text_width(text, s.as_str(), font));
                }
                wmax + 2.5 * line_h
            }
        };
        self.x.limit_category_span(ncat[0], dpr);
        self.x.layout_ticks(f64::from(spacing).max(line * 2.5));
        if self.x.opts.kind == AxisKind::Category {
            let maxw = f64::from(self.x.category_label_widths(text, font));
            let slot = self.x.slot_px();
            self.x.category_step = if slot > 0.0 {
                ((maxw + 2.0 * pad) / slot).ceil().max(1.0) as usize
            } else {
                1
            };
        }
        for id in [AxisId::Left, AxisId::Right] {
            let a = self.axis_mut(id);
            if a.opts.kind == AxisKind::Category {
                let slot = a.slot_px();
                a.category_step = if slot > 0.0 {
                    (line * 1.2 / slot).ceil().max(1.0) as usize
                } else {
                    1
                };
            }
        }
        let plot = RectPx {
            x: (origin_x + plot_x) as f32,
            y: (origin_y + top) as f32,
            w: plot_w as f32,
            h: plot_h as f32,
        };
        let content_left = origin_x as f32;
        let content_right = (origin_x + w) as f32;
        self.layout = PlotLayout {
            plot,
            x_axis: RectPx {
                x: plot.x,
                y: plot.bottom(),
                w: plot.w,
                h: (h - top - plot_h) as f32,
            },
            left_axis: RectPx {
                x: content_left,
                y: plot.y,
                w: (plot.x - content_left).max(0.0),
                h: plot.h,
            },
            right_axis: RectPx {
                x: plot.right(),
                y: plot.y,
                w: (content_right - plot.right()).max(0.0),
                h: plot.h,
            },
        };
    }

    /// The y axis whose ticks give the horizontal grid lines.
    pub(crate) fn grid_axis(&self) -> AxisId {
        if self.right.opts.visible || !self.left.opts.visible {
            AxisId::Right
        } else {
            AxisId::Left
        }
    }

    fn emit_grid(&mut self) {
        let plot = self.layout.plot;
        let stroke = StrokeStyle {
            width: Px(1.0),
            color: self.theme.grid,
            dash: LineDash::Solid,
        };
        let gy = self.grid_axis();
        let (xa, ya) = (
            &self.x,
            if gy == AxisId::Left {
                &self.left
            } else {
                &self.right
            },
        );
        let b = &mut FrameBuilder::new(&mut self.frame, LayerId::Background);
        if xa.opts.grid {
            for_each_grid_value(xa, |v| {
                let x = xa.to_px(v) as f32;
                if x.is_finite() && x >= plot.x && x <= plot.right() {
                    let x = x.floor() + 0.5;
                    b.line(
                        PointPx { x, y: plot.y },
                        PointPx {
                            x,
                            y: plot.bottom(),
                        },
                        stroke,
                    );
                }
            });
        }
        if ya.opts.grid {
            for_each_grid_value(ya, |v| {
                let y = ya.to_px(v) as f32;
                if y.is_finite() && y >= plot.y && y <= plot.bottom() {
                    let y = y.floor() + 0.5;
                    b.line(
                        PointPx { x: plot.x, y },
                        PointPx { x: plot.right(), y },
                        stroke,
                    );
                }
            });
        }
    }

    fn emit_marks(&mut self, text: &dyn TextMeasurer, font: FontStyleRef, line_h: f32, pad: f32) {
        let plot = self.layout.plot;
        let ctx = Ctx {
            geo: geometry!(self),
            font,
            line_h,
            pad,
            text,
        };
        let clip = self.reveal.map_or(plot, |r| r.clip(plot));
        self.frame.push_cmd(LayerId::Main, DrawCmd::PushClip(clip));
        {
            // Rule bands under the marks.
            let mut b = FrameBuilder::new(&mut self.frame, LayerId::Main);
            for (_, r) in self.rules.iter().filter(|r| r.1.to.is_some()) {
                draw::rule(&ctx, r, &mut b);
            }
        }
        draw::marks(&ctx, &self.marks, &mut self.scratch, &mut self.frame);
        let mut b = FrameBuilder::new(&mut self.frame, LayerId::Main);
        for (_, r) in self.rules.iter().filter(|r| r.1.to.is_none()) {
            draw::rule(&ctx, r, &mut b);
        }
        for (_, l) in &self.labels {
            draw::label(&ctx, l, &mut b);
        }
        self.frame.push_cmd(LayerId::Main, DrawCmd::PopClip);
        if self.revealing() {
            return;
        }
        // Rule labels on their axes, outside the clip.
        let mut b = FrameBuilder::new(&mut self.frame, LayerId::Main);
        for (_, r) in &self.rules {
            draw::rule_label(&ctx, r, &mut b);
        }
    }

    fn emit_axes(&mut self, text: &dyn TextMeasurer, font: FontStyleRef, line_h: f32, pad: f32) {
        let plot = self.layout.plot;
        let size = self.frame.size_px;
        let axis_stroke = StrokeStyle {
            width: Px(1.0),
            color: self.theme.axis_line,
            dash: LineDash::Solid,
        };
        let label = |align| Label {
            font,
            color: self.theme.text,
            align,
            bg: None,
        };
        let mut b = FrameBuilder::new(&mut self.frame, LayerId::Main);
        // x axis.
        let y = plot.bottom().floor() + 0.5;
        if self.x.opts.line_visible {
            b.line(
                PointPx { x: plot.x, y },
                PointPx { x: plot.right(), y },
                axis_stroke,
            );
        }
        if self.x.opts.visible {
            let ly = plot.bottom() + pad + line_h * 0.5;
            if self.x.opts.kind == AxisKind::Category {
                let n = self.x.category_count(0);
                let step = self.x.category_step.max(1);
                let (lo, hi) = self.x.view;
                let k0 = lo.floor().max(0.0) as usize;
                let k1 = (hi.ceil().max(0.0) as usize).min(n);
                for k in (k0..k1).filter(|k| k % step == 0) {
                    let Some(name) = self.x.categories.get(k) else {
                        continue;
                    };
                    let x = self.x.to_px(k as f64 + 0.5) as f32;
                    let half = text_width(text, name, font) * 0.5;
                    if x < plot.x || x > plot.right() || x - half < 0.0 || x + half > size.w {
                        continue;
                    }
                    b.text(PointPx { x, y: ly }, name, label(TextAlign::Center));
                }
            } else {
                for &t in &self.x.ticks {
                    let x = self.x.to_px(t.value) as f32;
                    if !(x >= plot.x - 0.5 && x <= plot.right() + 0.5) {
                        continue;
                    }
                    let mut s = StackStr::<64>::new();
                    self.x.write_tick(t, &mut s);
                    let half = text_width(text, s.as_str(), font) * 0.5;
                    if x - half < 0.0
                        || x + half > size.w
                        || rule_label_near(
                            &self.rules,
                            &self.x,
                            AxisId::X,
                            x,
                            half + pad,
                            text,
                            font,
                        )
                    {
                        continue;
                    }
                    b.text(PointPx { x, y: ly }, s.as_str(), label(TextAlign::Center));
                }
            }
            if let Some(title) = &self.x.opts.title {
                let y = ly + line_h + pad;
                b.text(
                    PointPx {
                        x: plot.x + plot.w * 0.5,
                        y,
                    },
                    title,
                    label(TextAlign::Center),
                );
            }
        }
        // y axes.
        for id in [AxisId::Left, AxisId::Right] {
            let a = if id == AxisId::Left {
                &self.left
            } else {
                &self.right
            };
            let (ex, tx, align) = if id == AxisId::Left {
                (plot.x.floor() - 0.5, plot.x - pad, TextAlign::Right)
            } else {
                (
                    plot.right().floor() + 0.5,
                    plot.right() + pad,
                    TextAlign::Left,
                )
            };
            if a.opts.line_visible {
                b.line(
                    PointPx { x: ex, y: plot.y },
                    PointPx {
                        x: ex,
                        y: plot.bottom(),
                    },
                    axis_stroke,
                );
            }
            if !a.opts.visible {
                continue;
            }
            let inside = |y: f32| {
                y >= plot.y + line_h * 0.5 - 1.0 && y <= plot.bottom() - line_h * 0.5 + 1.0
            };
            if a.opts.kind == AxisKind::Category {
                let n = a.category_count(0);
                let step = a.category_step.max(1);
                let (lo, hi) = a.view;
                let k0 = lo.floor().max(0.0) as usize;
                let k1 = (hi.ceil().max(0.0) as usize).min(n);
                for k in (k0..k1).filter(|k| k % step == 0) {
                    let Some(name) = a.categories.get(k) else {
                        continue;
                    };
                    let y = a.to_px(k as f64 + 0.5) as f32;
                    if y >= plot.y && y <= plot.bottom() {
                        b.text(PointPx { x: tx, y }, name, label(align));
                    }
                }
            } else {
                for &t in &a.ticks {
                    let y = a.to_px(t.value) as f32;
                    if !inside(y)
                        || rule_label_near(&self.rules, a, id, y, line_h * 0.5 + pad, text, font)
                    {
                        continue;
                    }
                    let mut s = StackStr::<64>::new();
                    a.write_tick(t, &mut s);
                    b.text(PointPx { x: tx, y }, s.as_str(), label(align));
                }
            }
            if let Some(title) = &a.opts.title {
                let y = plot.y - pad - line_h * 0.5;
                let (x, al) = if id == AxisId::Left {
                    (plot.x, TextAlign::Left)
                } else {
                    (plot.right(), TextAlign::Right)
                };
                b.text(PointPx { x, y }, title, label(al));
            }
        }
    }
}

/// Calls `f` with the grid values of `a`: ticks, or the slot boundaries in
/// view on a category axis.
fn for_each_grid_value(a: &Axis, mut f: impl FnMut(f64)) {
    if a.opts.kind == AxisKind::Category {
        let (lo, hi) = a.view;
        let k0 = lo.ceil().max(0.0) as usize;
        let k1 = hi.floor().max(0.0) as usize;
        for k in k0..=k1 {
            f(k as f64);
        }
    } else {
        for &TickLabel { value, .. } in &a.ticks {
            f(value);
        }
    }
}

/// Whether the label of a rule on axis `id` comes within `reach` px of a
/// tick label at `p` (so the tick label is left out, as on chart axes). Along x,
/// `reach` is the tick label's half width plus a gap and the rule label's
/// half width is added; along y it is half a line plus a gap and the rule
/// label's half height is added.
fn rule_label_near(
    rules: &[(RuleId, RuleOptions)],
    a: &Axis,
    id: AxisId,
    p: f32,
    reach: f32,
    text: &dyn TextMeasurer,
    font: FontStyleRef,
) -> bool {
    rules.iter().any(|(_, r)| {
        if r.label_place == RuleLabelPlace::Inside {
            return false;
        }
        let Some(t) = r.label.as_deref().filter(|t| !t.is_empty() && r.axis == id) else {
            return false;
        };
        let q = a.to_px(r.value) as f32;
        let own = if id == AxisId::X {
            text_width(text, t, font) * 0.5
        } else {
            text.line_height(font) * 0.5
        };
        (q - p).abs() < reach + own
    })
}

/// Formats a crosshair coordinate label with the axis' own formatter.
fn crosshair_label<'a>(a: &'a Axis, value: f64, buf: &'a mut StackStr<64>) -> &'a str {
    if a.opts.kind == AxisKind::Category {
        let k = value.floor();
        if k >= 0.0
            && let Some(name) = a.categories.get(k as usize)
        {
            return name;
        }
    }
    if let AxisFormat::Date { utc_offset_min } = a.opts.format
        && a.opts.kind != AxisKind::Category
    {
        let off = i64::from(utc_offset_min) * 60_000;
        let _ = format_crosshair_time(value as i64 + off, buf);
        return buf.as_str();
    }
    a.write_tick(
        TickLabel {
            value,
            weight: TickWeight::Second,
        },
        buf,
    );
    buf.as_str()
}

fn check_rule(r: &RuleOptions) -> Result<()> {
    if !r.value.is_finite() || r.to.is_some_and(|t| !t.is_finite()) {
        return Err(Error::InvalidArgument("rule values must be finite"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrochart_core::testing::MonoMeasurer;

    fn plot() -> Plot {
        let mut p = Plot::new(PlotOptions::default());
        p.resize(SizeCss { w: 600.0, h: 400.0 }, 1.0);
        p.set_axis(
            AxisId::Right,
            AxisOptions {
                range: AxisRange::Fixed(0.0, 9.0),
                ..AxisOptions::linear()
            },
        )
        .expect("right axis");
        let m = p
            .add_mark(MarkKind::Line, MarkOptions::default())
            .expect("mark");
        p.set_data(m, MarkData::xy(vec![0.0, 1.0], vec![1.0, 2.0]))
            .expect("data");
        p
    }

    #[test]
    fn axis_auto_reports_fit_and_explicit_views() {
        let mut p = plot();
        assert!(
            !p.axis_auto(AxisId::Right),
            "the fixture pins the right axis"
        );
        assert!(p.axis_auto(AxisId::X));
        p.set_axis(AxisId::Right, AxisOptions::linear())
            .expect("automatic right axis");
        assert!(p.axis_auto(AxisId::Right));
        p.set_view(AxisId::Right, 0.0, 1.0).expect("right view");
        assert!(!p.axis_auto(AxisId::Right));
        p.set_view(AxisId::X, 0.0, 1.0).expect("x view");
        assert!(!p.axis_auto(AxisId::X));
        p.fit();
        assert!(p.axis_auto(AxisId::X));
        assert!(p.axis_auto(AxisId::Right));
    }

    fn right_width(p: &mut Plot) -> f32 {
        p.build_frame(0.0, &MonoMeasurer);
        p.layout().right_axis.w
    }

    fn text_runs(frame: &Frame) -> usize {
        frame
            .layers
            .iter()
            .flat_map(|layer| &layer.cmds)
            .map(|cmd| match cmd {
                DrawCmd::Text(span) => span.len as usize,
                _ => 0,
            })
            .sum()
    }

    fn layer_lines(frame: &Frame, layer: LayerId) -> u32 {
        frame.layers[layer as usize]
            .cmds
            .iter()
            .map(|cmd| match cmd {
                DrawCmd::Lines(span) => span.len,
                _ => 0,
            })
            .sum()
    }

    fn layer_text_runs(frame: &Frame, layer: LayerId) -> usize {
        frame.layers[layer as usize]
            .cmds
            .iter()
            .map(|cmd| match cmd {
                DrawCmd::Text(span) => span.len as usize,
                _ => 0,
            })
            .sum()
    }

    fn layer_lines_inst(frame: &Frame, layer: LayerId) -> Vec<ferrochart_core::frame::LineInst> {
        frame.layers[layer as usize]
            .cmds
            .iter()
            .flat_map(|cmd| match cmd {
                DrawCmd::Lines(span) => frame.pools.lines[span.range()].to_vec(),
                _ => Vec::new(),
            })
            .collect()
    }

    fn overlay_texts(p: &Plot) -> Vec<(String, ferrochart_core::frame::TextRun)> {
        let f = p.frame();
        f.layers[LayerId::Overlay as usize]
            .cmds
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::Text(span) => Some(*span),
                _ => None,
            })
            .flat_map(|span| f.pools.text_runs[span.range()].iter().copied())
            .map(|run| (f.pools.text_of(run.text).to_owned(), run))
            .collect()
    }

    fn crosshair_at(p: &Plot) -> (f32, f32) {
        let lines = layer_lines_inst(p.frame(), LayerId::Overlay);
        let x = lines
            .iter()
            .find(|l| (l.from.x - l.to.x).abs() < f32::EPSILON)
            .expect("vertical crosshair line")
            .from
            .x;
        let y = lines
            .iter()
            .find(|l| (l.from.y - l.to.y).abs() < f32::EPSILON)
            .expect("horizontal crosshair line")
            .from
            .y;
        (x, y)
    }

    fn move_pointer(p: &mut Plot, x: f32, y: f32) -> ferrochart_core::interaction::CursorIcon {
        use ferrochart_core::geom::PointCss;
        use ferrochart_core::interaction::{InputEvent, Modifiers, PointerKind};
        p.handle_input(InputEvent::PointerMove {
            id: 0,
            kind: PointerKind::Mouse,
            pos: PointCss { x, y },
            mods: Modifiers::default(),
            time_ms: 0.0,
        })
        .cursor
    }

    #[test]
    fn axis_line_visibility_leaves_labels_and_grid_alone() {
        let mut p = plot();
        p.build_frame(0.0, &MonoMeasurer);
        let labels = text_runs(p.frame());
        // x and right: the left axis is hidden by default.
        assert_eq!(layer_lines(p.frame(), LayerId::Main), 2);
        assert!(labels > 0);
        let grid = layer_lines(p.frame(), LayerId::Background);
        assert!(grid > 0);
        let mut x = p.axis(AxisId::X).clone();
        x.line_visible = false;
        p.set_axis(AxisId::X, x).expect("x axis");
        p.build_frame(0.0, &MonoMeasurer);
        assert_eq!(layer_lines(p.frame(), LayerId::Main), 1);
        assert_eq!(text_runs(p.frame()), labels);
        assert_eq!(layer_lines(p.frame(), LayerId::Background), grid);
    }

    #[test]
    fn hidden_options_hide_the_line_and_labels() {
        let mut p = plot();
        p.build_frame(0.0, &MonoMeasurer);
        let labels = text_runs(p.frame());
        let x = p.axis(AxisId::X).clone().hidden();
        assert!(!x.visible);
        assert!(!x.line_visible, "hidden() clears the line too");
        p.set_axis(AxisId::X, x).expect("x axis");
        p.build_frame(0.0, &MonoMeasurer);
        // The right axis line remains.
        assert_eq!(layer_lines(p.frame(), LayerId::Main), 1);
        assert!(text_runs(p.frame()) < labels);
    }

    #[test]
    fn x_axis_line_and_labels_are_independent() {
        for (visible, line_visible, lines, labels_hidden) in [
            (true, true, 2, false),
            (true, false, 1, false),
            (false, true, 2, true),
            (false, false, 1, true),
        ] {
            let mut p = plot();
            p.build_frame(0.0, &MonoMeasurer);
            let labels = text_runs(p.frame());
            let mut x = p.axis(AxisId::X).clone();
            x.visible = visible;
            x.line_visible = line_visible;
            p.set_axis(AxisId::X, x).expect("x axis");
            p.build_frame(0.0, &MonoMeasurer);
            assert_eq!(
                layer_lines(p.frame(), LayerId::Main),
                lines,
                "visible={visible} line_visible={line_visible}"
            );
            assert_eq!(
                text_runs(p.frame()) < labels,
                labels_hidden,
                "visible={visible} line_visible={line_visible}"
            );
        }
    }

    #[test]
    fn y_axis_line_and_labels_are_independent() {
        for (visible, line_visible, lines, labels_hidden) in [
            (true, true, 1, false),
            (true, false, 0, false),
            (false, true, 1, true),
            (false, false, 0, true),
        ] {
            let mut p = plot();
            let mut x = p.axis(AxisId::X).clone();
            x.line_visible = false;
            p.set_axis(AxisId::X, x).expect("x axis");
            p.build_frame(0.0, &MonoMeasurer);
            let labels = text_runs(p.frame());
            let mut right = p.axis(AxisId::Right).clone();
            right.visible = visible;
            right.line_visible = line_visible;
            p.set_axis(AxisId::Right, right).expect("right axis");
            p.build_frame(0.0, &MonoMeasurer);
            assert_eq!(
                layer_lines(p.frame(), LayerId::Main),
                lines,
                "visible={visible} line_visible={line_visible}"
            );
            assert_eq!(
                text_runs(p.frame()) < labels,
                labels_hidden,
                "visible={visible} line_visible={line_visible}"
            );
        }
    }

    #[test]
    fn grid_ignores_axis_visibility() {
        let mut p = plot();
        for id in [AxisId::X, AxisId::Right] {
            let mut a = p.axis(id).clone();
            a.visible = false;
            a.line_visible = false;
            a.grid = true;
            p.set_axis(id, a).expect("axis");
        }
        p.build_frame(0.0, &MonoMeasurer);
        assert!(layer_lines(p.frame(), LayerId::Background) > 0);
        assert_eq!(layer_lines(p.frame(), LayerId::Main), 0);
        assert_eq!(text_runs(p.frame()), 0);
    }

    #[test]
    fn grid_follows_its_own_flag() {
        let mut p = plot();
        p.build_frame(0.0, &MonoMeasurer);
        assert!(layer_lines(p.frame(), LayerId::Background) > 0);
        for id in [AxisId::X, AxisId::Right] {
            let mut a = p.axis(id).clone();
            a.line_visible = false;
            a.grid = false;
            p.set_axis(id, a).expect("axis");
        }
        p.build_frame(0.0, &MonoMeasurer);
        assert_eq!(layer_lines(p.frame(), LayerId::Background), 0);
        assert_eq!(layer_lines(p.frame(), LayerId::Main), 0);
        // Ticks and labels stay when only the line and grid are off.
        assert!(text_runs(p.frame()) > 0);
    }

    #[test]
    fn axis_rule_labels_widen_the_axis() {
        let mut p = plot();
        let bare = right_width(&mut p);
        p.add_rule(RuleOptions {
            axis: AxisId::Right,
            value: 5.0,
            label: Some("a much longer target".into()),
            ..RuleOptions::default()
        })
        .expect("rule");
        assert!(right_width(&mut p) > bare);
    }

    #[test]
    fn inside_rule_labels_do_not_widen_the_axis() {
        let mut p = plot();
        let bare = right_width(&mut p);
        p.add_rule(RuleOptions {
            axis: AxisId::Right,
            value: 5.0,
            label: Some("a much longer target".into()),
            label_place: RuleLabelPlace::Inside,
            ..RuleOptions::default()
        })
        .expect("rule");
        let wide = right_width(&mut p);
        assert!((wide - bare).abs() < f32::EPSILON, "{wide} != {bare}");
    }

    #[test]
    fn inside_rule_labels_are_hidden_during_reveal() {
        let mut p = plot();
        p.add_rule(RuleOptions {
            axis: AxisId::Right,
            value: 5.0,
            label: Some("target".into()),
            label_place: RuleLabelPlace::Inside,
            ..RuleOptions::default()
        })
        .expect("rule");
        p.build_frame(0.0, &MonoMeasurer);
        let full = text_runs(p.frame());
        p.set_reveal(Some(Reveal {
            progress: 0.3,
            pen: None,
        }));
        p.build_frame(0.0, &MonoMeasurer);
        let during = text_runs(p.frame());
        assert!(during < full, "{during} of {full}");
    }

    #[test]
    fn hidden_axis_hides_its_rules() {
        let mut p = plot();
        p.build_frame(0.0, &MonoMeasurer);
        let bare = layer_lines(p.frame(), LayerId::Main);
        p.add_rule(RuleOptions {
            axis: AxisId::Right,
            value: 5.0,
            label: Some("target".into()),
            label_place: RuleLabelPlace::Inside,
            ..RuleOptions::default()
        })
        .expect("rule");
        p.build_frame(0.0, &MonoMeasurer);
        assert_eq!(layer_lines(p.frame(), LayerId::Main), bare + 1);
        let mut right = p.axis(AxisId::Right).clone();
        right.visible = false;
        p.set_axis(AxisId::Right, right).expect("right axis");
        p.build_frame(0.0, &MonoMeasurer);
        assert_eq!(layer_lines(p.frame(), LayerId::Main), bare);
    }

    /// Without a left axis or titles the plot starts at the frame edge; a
    /// hidden x axis leaves no bottom gutter.
    #[test]
    fn hidden_axes_and_titles_leave_no_gutter() {
        let mut p = Plot::new(PlotOptions::default());
        p.resize(SizeCss { w: 600.0, h: 400.0 }, 1.0);
        p.build_frame(0.0, &MonoMeasurer);
        let layout = p.layout();
        assert_eq!(layout.plot.x, 0.0);
        assert_eq!(layout.plot.y, 0.0);
        assert!(layout.x_axis.h > 0.0, "the visible x axis keeps its height");
        assert_eq!(layout.plot.bottom(), layout.x_axis.y);

        let x = p.axis(AxisId::X).clone().hidden();
        p.set_axis(AxisId::X, x).expect("x axis");
        p.build_frame(0.0, &MonoMeasurer);
        let layout = p.layout();
        assert_eq!(layout.x_axis.h, 0.0);
        assert_eq!(layout.plot.bottom(), 400.0);
        assert_eq!(layout.plot.y, 0.0);

        // A visible left axis reserves a gutter; its labels keep a pad inset.
        let left = p.axis(AxisId::Left).clone();
        p.set_axis(
            AxisId::Left,
            AxisOptions {
                visible: true,
                ..left
            },
        )
        .expect("left axis");
        p.build_frame(0.0, &MonoMeasurer);
        let layout = p.layout();
        assert!(layout.plot.x > 6.0, "left gutter {}", layout.plot.x);
        assert_eq!(layout.left_axis.w, layout.plot.x);
    }

    #[test]
    fn padding_insets_the_plot_and_axes() {
        use ferrochart_core::appearance::Padding;

        let mut p = Plot::new(PlotOptions {
            padding: Padding::all(Css(8.0)),
            ..PlotOptions::default()
        });
        p.resize(SizeCss { w: 600.0, h: 400.0 }, 2.0);
        p.build_frame(0.0, &MonoMeasurer);
        let layout = p.layout();
        assert_eq!(layout.plot.x, 16.0);
        assert_eq!(layout.plot.y, 16.0);
        assert_eq!(layout.left_axis.x, 16.0);
        assert_eq!(layout.x_axis.y + layout.x_axis.h, 784.0);
        assert_eq!(layout.right_axis.x + layout.right_axis.w, 1184.0);

        let x = p.axis(AxisId::X).clone().hidden();
        p.set_axis(AxisId::X, x).expect("x axis");
        p.build_frame(0.0, &MonoMeasurer);
        let layout = p.layout();
        assert_eq!(layout.x_axis.h, 0.0);
        assert_eq!(layout.plot.bottom(), 784.0);
        assert_eq!(layout.plot.y, 16.0);
    }

    #[test]
    fn double_click_fits_the_clicked_axis_or_all() {
        use ferrochart_core::geom::PointCss;
        use ferrochart_core::interaction::{Button, InputEvent};

        let mut p = Plot::new(PlotOptions::default());
        p.resize(SizeCss { w: 600.0, h: 400.0 }, 1.0);
        p.set_axis(AxisId::Left, AxisOptions::linear())
            .expect("left axis");
        let m = p
            .add_mark(MarkKind::Line, MarkOptions::default())
            .expect("mark");
        p.set_data(m, MarkData::xy(vec![0.0, 1.0], vec![1.0, 2.0]))
            .expect("data");
        p.build_frame(0.0, &MonoMeasurer);

        let double_click = |p: &mut Plot, r: RectPx| {
            let pos = PointCss {
                x: r.x + r.w * 0.5,
                y: r.y + r.h * 0.5,
            };
            p.handle_input(InputEvent::DoubleClick {
                pos,
                button: Button::Left,
            })
        };
        let all_manual = |p: &mut Plot| {
            p.set_view(AxisId::X, 0.0, 1.0).expect("x view");
            p.set_view(AxisId::Left, 1.0, 2.0).expect("left view");
            p.set_view(AxisId::Right, 2.0, 3.0).expect("right view");
        };

        all_manual(&mut p);
        let layout = p.layout();
        assert!(double_click(&mut p, layout.x_axis).consumed);
        assert!(p.axis_auto(AxisId::X));
        assert!(!p.axis_auto(AxisId::Left));
        assert!(!p.axis_auto(AxisId::Right));

        p.set_view(AxisId::X, 0.0, 1.0).expect("x view");
        let layout = p.layout();
        assert!(double_click(&mut p, layout.left_axis).consumed);
        assert!(p.axis_auto(AxisId::Left));
        assert!(!p.axis_auto(AxisId::X));
        assert!(!p.axis_auto(AxisId::Right));

        p.set_view(AxisId::Left, 1.0, 2.0).expect("left view");
        let layout = p.layout();
        assert!(double_click(&mut p, layout.right_axis).consumed);
        assert!(p.axis_auto(AxisId::Right));
        assert!(!p.axis_auto(AxisId::X));
        assert!(!p.axis_auto(AxisId::Left));

        all_manual(&mut p);
        let layout = p.layout();
        assert!(double_click(&mut p, layout.plot).consumed);
        assert!(p.axis_auto(AxisId::X));
        assert!(p.axis_auto(AxisId::Left));
        assert!(p.axis_auto(AxisId::Right));
    }

    #[test]
    fn crosshair_modes_draw_lines_labels_and_cursor() {
        use ferrochart_core::appearance::CrosshairStyle;
        use ferrochart_core::geom::PointCss;
        use ferrochart_core::interaction::{CrosshairMode, CursorIcon};

        let mut p = plot();
        p.build_frame(0.0, &MonoMeasurer);
        let rect = p.layout().plot;
        // Left of the line's data extent: inside the plot, no hovered element.
        let (px, py) = (rect.x + 2.0, rect.y + rect.h * 0.5);
        assert!(p.hit_test(PointCss { x: px, y: py }).is_none());

        assert_eq!(move_pointer(&mut p, px, py), CursorIcon::Default);
        p.build_frame(0.0, &MonoMeasurer);
        assert_eq!(layer_lines(p.frame(), LayerId::Overlay), 0);
        assert_eq!(layer_text_runs(p.frame(), LayerId::Overlay), 0);

        p.set_crosshair_mode(CrosshairMode::Normal);
        assert_eq!(p.crosshair_mode(), CrosshairMode::Normal);
        assert_eq!(move_pointer(&mut p, px, py), CursorIcon::Default);
        p.set_cursor_crosshair(true);
        assert!(p.cursor_crosshair());
        assert_eq!(move_pointer(&mut p, px, py), CursorIcon::Crosshair);
        p.build_frame(0.0, &MonoMeasurer);
        assert_eq!(layer_lines(p.frame(), LayerId::Overlay), 2);
        assert_eq!(layer_text_runs(p.frame(), LayerId::Overlay), 2);
        let bg = p.theme().crosshair_label_bg;
        let fg = p.theme().crosshair_label_text;
        let mut runs = Vec::new();
        for cmd in &p.frame().layers[LayerId::Overlay as usize].cmds {
            if let DrawCmd::Text(span) = cmd {
                for run in &p.frame().pools.text_runs[span.range()] {
                    runs.push(run);
                }
            }
        }
        assert_eq!(runs.len(), 2);
        for run in runs {
            assert_eq!(run.color, fg);
            assert_eq!(run.bg.map(|b| b.color), Some(bg));
        }

        p.set_crosshair_style(CrosshairStyle {
            vertical: false,
            labels: false,
            ..CrosshairStyle::default()
        });
        assert_eq!(
            p.crosshair_style(),
            CrosshairStyle {
                vertical: false,
                labels: false,
                ..CrosshairStyle::default()
            }
        );
        p.build_frame(0.0, &MonoMeasurer);
        assert_eq!(layer_lines(p.frame(), LayerId::Overlay), 1);
        assert_eq!(layer_text_runs(p.frame(), LayerId::Overlay), 0);

        p.set_hover_highlight(false);
        assert!(!p.hover_highlight());
        p.set_crosshair_mode(CrosshairMode::Hidden);
        assert_eq!(move_pointer(&mut p, px, py), CursorIcon::Crosshair);
        p.set_cursor_crosshair(false);
        assert!(!p.cursor_crosshair());
        assert_eq!(move_pointer(&mut p, px, py), CursorIcon::Default);
        p.build_frame(0.0, &MonoMeasurer);
        assert_eq!(layer_lines(p.frame(), LayerId::Overlay), 0);
    }

    #[test]
    fn hover_cursor_reports_pointer_then_optional_crosshair() {
        use ferrochart_core::interaction::CursorIcon;

        let mut p = plot();
        p.build_frame(0.0, &MonoMeasurer);
        let x0 = p.value_to_px(AxisId::X, 0.0).expect("x px").0;
        let y0 = p.value_to_px(AxisId::Right, 1.0).expect("y px").0;
        assert_eq!(move_pointer(&mut p, x0, y0), CursorIcon::Pointer);
        let rect = p.layout().plot;
        let (px, py) = (rect.x + 2.0, rect.y + 2.0);
        assert_eq!(move_pointer(&mut p, px, py), CursorIcon::Default);
        p.set_cursor_crosshair(true);
        assert_eq!(move_pointer(&mut p, px, py), CursorIcon::Crosshair);
        // A hovered element still wins over the crosshair cursor.
        assert_eq!(move_pointer(&mut p, x0, y0), CursorIcon::Pointer);
    }

    #[test]
    fn crosshair_labels_are_drawn_without_lines() {
        use ferrochart_core::appearance::CrosshairStyle;
        use ferrochart_core::interaction::CrosshairMode;

        let mut p = plot();
        p.build_frame(0.0, &MonoMeasurer);
        p.set_crosshair_mode(CrosshairMode::Normal);
        p.set_crosshair_style(CrosshairStyle {
            vertical: false,
            horizontal: false,
            ..CrosshairStyle::default()
        });
        let rect = p.layout().plot;
        move_pointer(&mut p, rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
        p.build_frame(0.0, &MonoMeasurer);
        assert_eq!(layer_lines(p.frame(), LayerId::Overlay), 0);
        assert_eq!(layer_text_runs(p.frame(), LayerId::Overlay), 2);
    }

    #[test]
    fn magnet_crosshair_respects_radius_and_falls_back_to_pointer() {
        use ferrochart_core::interaction::CrosshairMode;

        let mut p = plot();
        p.build_frame(0.0, &MonoMeasurer);
        p.set_crosshair_mode(CrosshairMode::Magnet);
        let x0 = p.value_to_px(AxisId::X, 0.0).expect("x px").0;
        let y0 = p.value_to_px(AxisId::Right, 1.0).expect("y px").0;
        let (px, py) = (x0 + 3.0, y0 + 4.0);
        move_pointer(&mut p, px, py);
        p.build_frame(0.0, &MonoMeasurer);
        let (cx, cy) = crosshair_at(&p);
        assert!((cx - (x0.floor() + 0.5)).abs() < 0.01, "snapped x {cx}");
        assert!((cy - (y0.floor() + 0.5)).abs() < 0.01, "snapped y {cy}");

        p.set_cursor_radius(2.0);
        assert!((p.cursor_radius() - 2.0).abs() < f32::EPSILON);
        move_pointer(&mut p, px, py);
        p.build_frame(0.0, &MonoMeasurer);
        let (cx, cy) = crosshair_at(&p);
        assert!((cx - (px.floor() + 0.5)).abs() < 0.01, "raw x {cx}");
        assert!((cy - (py.floor() + 0.5)).abs() < 0.01, "raw y {cy}");

        p.set_cursor_radius(6.0);
        let rect = p.layout().plot;
        let (fx, fy) = (rect.x + 2.0, rect.y + 2.0);
        move_pointer(&mut p, fx, fy);
        p.build_frame(0.0, &MonoMeasurer);
        let (cx, cy) = crosshair_at(&p);
        assert!((cx - (fx.floor() + 0.5)).abs() < 0.01, "fallback x {cx}");
        assert!((cy - (fy.floor() + 0.5)).abs() < 0.01, "fallback y {cy}");
        assert_eq!(layer_text_runs(p.frame(), LayerId::Overlay), 2);
    }

    #[test]
    fn crosshair_draws_labels_for_both_visible_y_axes() {
        use ferrochart_core::interaction::CrosshairMode;

        let mut p = plot();
        let mut left = p.axis(AxisId::Left).clone();
        left.visible = true;
        p.set_axis(AxisId::Left, left).expect("left axis");
        p.build_frame(0.0, &MonoMeasurer);
        p.set_crosshair_mode(CrosshairMode::Normal);
        let rect = p.layout().plot;
        move_pointer(&mut p, rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
        p.build_frame(0.0, &MonoMeasurer);
        let runs = overlay_texts(&p);
        assert_eq!(runs.len(), 3, "{runs:?}");
        let pad = p.theme().axis_padding.to_px(p.dpr).0.round();
        let right = runs
            .iter()
            .find(|(_, r)| r.align == TextAlign::Left && r.bg.is_some())
            .expect("right axis label");
        assert!((right.1.pos.x - (rect.right() + pad)).abs() < 0.01);
        let left_run = runs
            .iter()
            .find(|(_, r)| r.align == TextAlign::Right && r.bg.is_some())
            .expect("left axis label");
        assert!((left_run.1.pos.x - (rect.x - pad)).abs() < 0.01);

        let mut right_axis = p.axis(AxisId::Right).clone();
        right_axis.visible = false;
        p.set_axis(AxisId::Right, right_axis).expect("right axis");
        p.build_frame(0.0, &MonoMeasurer);
        let rect = p.layout().plot;
        move_pointer(&mut p, rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
        p.build_frame(0.0, &MonoMeasurer);
        let runs = overlay_texts(&p);
        assert_eq!(runs.len(), 2, "{runs:?}");
        assert!(runs.iter().all(|(_, r)| r.align != TextAlign::Left));
    }

    #[test]
    fn crosshair_date_label_includes_time() {
        use ferrochart_core::interaction::CrosshairMode;

        let t = 1_710_513_000_000_i64; // 2024-03-15 14:30 UTC
        let mut p = Plot::new(PlotOptions::default());
        p.resize(SizeCss { w: 600.0, h: 400.0 }, 1.0);
        p.set_axis(
            AxisId::X,
            AxisOptions {
                format: AxisFormat::Date { utc_offset_min: 0 },
                range: AxisRange::Fixed((t - 1_800_000) as f64, (t + 1_800_000) as f64),
                ..AxisOptions::linear()
            },
        )
        .expect("x date axis");
        p.set_axis(
            AxisId::Right,
            AxisOptions {
                range: AxisRange::Fixed(0.0, 10.0),
                ..AxisOptions::linear()
            },
        )
        .expect("right axis");
        p.build_frame(0.0, &MonoMeasurer);
        p.set_crosshair_mode(CrosshairMode::Normal);
        let rect = p.layout().plot;
        let px = p
            .value_to_px(AxisId::X, (t + 30_000) as f64)
            .expect("x px")
            .0;
        move_pointer(&mut p, px, rect.y + rect.h * 0.5);
        p.build_frame(0.0, &MonoMeasurer);
        let runs = overlay_texts(&p);
        let labels: Vec<_> = runs
            .iter()
            .filter(|(text, _)| text.contains("2024-03-15"))
            .collect();
        assert_eq!(labels.len(), 1, "{runs:?}");
        assert_eq!(labels[0].0, "2024-03-15 14:30");
    }

    #[test]
    fn magnet_crosshair_snaps_to_nearest_drawn_point() {
        use ferrochart_core::interaction::CrosshairMode;

        let mut p = plot();
        p.build_frame(0.0, &MonoMeasurer);
        p.set_crosshair_mode(CrosshairMode::Magnet);
        let x0 = p.value_to_px(AxisId::X, 0.0).expect("x px").0;
        let y0 = p.value_to_px(AxisId::Right, 1.0).expect("y px").0;
        let (px, py) = (x0 + 3.0, y0 + 4.0);
        move_pointer(&mut p, px, py);
        p.build_frame(0.0, &MonoMeasurer);
        let lines = layer_lines_inst(p.frame(), LayerId::Overlay);
        let vertical = lines
            .iter()
            .find(|l| (l.from.x - l.to.x).abs() < f32::EPSILON)
            .expect("vertical crosshair line");
        let horizontal = lines
            .iter()
            .find(|l| (l.from.y - l.to.y).abs() < f32::EPSILON)
            .expect("horizontal crosshair line");
        assert!(
            (vertical.from.x - (x0.floor() + 0.5)).abs() < 0.01,
            "snapped x {} vs {}",
            vertical.from.x,
            x0.floor() + 0.5
        );
        assert!(
            (horizontal.from.y - (y0.floor() + 0.5)).abs() < 0.01,
            "snapped y {} vs {}",
            horizontal.from.y,
            y0.floor() + 0.5
        );
    }
}
