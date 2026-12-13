// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Adapters from the core axis, presentation and series model to the vendor
//! `Plot` axis, mark data and mark options.

use ferrochart_core::Error;
use ferrochart_core::frame::LineDash;
use ferrochart_core::geom::{Css, Rgba};
use ferrochart_plot::{
    AxisId, AxisOptions, AxisRange, MarkData, MarkKind as PlotMarkKind, MarkOptions,
};
use vvv_core::{
    AxisKind, AxisStyle, Color, Dataset, KeyKind, LineStyle, MarkKind, Presentation,
    SERIES_PALETTE, Series, YAxis,
};

pub(super) fn axis_options(series: &Series, style: AxisStyle) -> AxisOptions {
    let mut options = match (series.axis_kind(), series.domain_key()) {
        (_, KeyKind::Timestamp) => AxisOptions::date(),
        (AxisKind::Categorical, _) => AxisOptions::category(),
        _ => AxisOptions::linear(),
    };
    // A 3% horizontal air margin matches the `Chart` auto fit; a category
    // axis keeps its own zero margin.
    if series.axis_kind() != AxisKind::Categorical {
        options.range = AxisRange::Auto {
            include_zero: false,
            margin: 0.03,
        };
    }
    options.visible = style.visible.unwrap_or(options.visible);
    options.line_visible = style.line_visible.unwrap_or(false);
    options.grid = style
        .grid
        .unwrap_or(series.axis_kind() != AxisKind::Categorical);
    options
}

/// Vendor mark kind for a presentation mark.
pub(super) fn plot_mark_kind(kind: MarkKind) -> PlotMarkKind {
    match kind {
        MarkKind::Line => PlotMarkKind::Line,
        MarkKind::Area => PlotMarkKind::Area,
        MarkKind::Scatter => PlotMarkKind::Scatter,
        MarkKind::Bars => PlotMarkKind::Bars,
        // `candles` and `ohlc-bars` need OHLC bars; on a non-OHLC dataset
        // they fall back to a line so the mark stays visible instead of being
        // ignored (the command rejects these marks on X-Y data).
        MarkKind::Candles | MarkKind::OhlcBars => PlotMarkKind::Line,
    }
}

/// Value-axis options for one side.
pub(super) fn y_axis_options(log: bool, used: bool, style: AxisStyle) -> AxisOptions {
    let mut options = if log {
        AxisOptions::log()
    } else {
        AxisOptions::linear()
    };
    // Mirror the core's 10% price fit padding; bars and areas still snap to
    // zero. Matches the `Chart` PRICE_MARGINS.
    options.range = AxisRange::Auto {
        include_zero: false,
        margin: 0.10,
    };
    options.visible = style.visible.unwrap_or(used);
    options.line_visible = style.line_visible.unwrap_or(false);
    options.grid = style.grid.unwrap_or(true);
    options
}

/// Whether a visible series requests a log axis on `axis`.
pub(super) fn log_axis(dataset: &Dataset, axis: YAxis) -> bool {
    dataset.series.iter().any(|named| {
        named.presentation.visible && named.presentation.log && named.presentation.y_axis == axis
    })
}

/// Whether a visible series uses `axis` at all.
pub(super) fn uses_axis(dataset: &Dataset, axis: YAxis) -> bool {
    dataset
        .series
        .iter()
        .any(|named| named.presentation.visible && named.presentation.y_axis == axis)
}

/// Rejects non-positive values on a log axis before rendering.
pub(super) fn validate_log_axis(dataset: &Dataset, axis: YAxis) -> Result<(), Error> {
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

/// Vendor mark data for one core series.
pub(super) fn mark_data(series: &Series, x_scale: f64, presentation: &Presentation) -> MarkData {
    let x = series
        .points()
        .iter()
        .map(|point| point.x * x_scale)
        .collect();
    let y = series.points().iter().map(|point| point.y).collect();
    let mut data = MarkData::xy(x, y);
    // The vendor sizes scatter dots per point, not through `MarkOptions`.
    // `marker-size` owns that diameter; `None` keeps the vendor default.
    if presentation.mark == MarkKind::Scatter
        && let Some(size) = presentation.marker_size
    {
        data.size = Some(vec![size; data.len()]);
    }
    data
}

/// Vendor mark options for one series presentation.
pub(super) fn mark_options(
    presentation: &Presentation,
    index: usize,
    stack: Option<u32>,
) -> MarkOptions {
    let base_color = Rgba::hex(resolved_color(presentation, index).to_rgb24());
    // One fill-opacity key for every fill mark: `area` fades through the
    // vendor's `fill_alpha` (its edge stays opaque); bars and scatter dots
    // carry the alpha on their color. `line` has no fill. Areas use 0.25 to
    // match the plot engine's default fill.
    let fill_alpha = presentation.fill_alpha.unwrap_or(match presentation.mark {
        MarkKind::Area => 0.25,
        _ => 1.0,
    });
    let color = match presentation.mark {
        MarkKind::Area | MarkKind::Line | MarkKind::Candles | MarkKind::OhlcBars => base_color,
        MarkKind::Scatter | MarkKind::Bars => {
            base_color.with_alpha((fill_alpha * 255.0).round() as u8)
        }
    };
    let down_color = presentation.down_color.map(|c| Rgba::hex(c.to_rgb24()));
    // An area's fill below the base falls back to the theme down color, so the
    // two sides of the base read as up/down; other marks keep `None` unless
    // the series sets a down color (bars use it for declining items).
    let down_color = match presentation.mark {
        MarkKind::Area => Some(down_color.unwrap_or(crate::theme::GRUVBOX_DARK.down)),
        _ => down_color,
    };
    MarkOptions {
        y_axis: match presentation.y_axis {
            YAxis::Left => AxisId::Left,
            YAxis::Right => AxisId::Right,
        },
        color: Some(color),
        down_color,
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
        band: presentation.band.unwrap_or(f32::NAN),
        visible: presentation.visible,
        ..MarkOptions::default()
    }
}

/// Stack ids by presentation stack name, numbered from 1 in first-seen order.
pub(super) fn stack_ids(dataset: &Dataset) -> Vec<Option<u32>> {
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
