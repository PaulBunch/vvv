// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Core annotations as a first-party `LayerPlugin` overlay resolved in logical
//! coordinates.

use ferrochart_core::Error;
use ferrochart_core::data::PaneId;
use ferrochart_core::drawing::{FrameBuilder, Label};
use ferrochart_core::frame::{LineDash, StrokeStyle, TextAlign};
use ferrochart_core::geom::{Css, PointPx, RectPx};
use ferrochart_core::plugin::{LayerCtx, LayerPlugin, LayerPosition};
use vvv_core::{Anchor, Annotation, LineStyle, PRIMARY_PANE, PaneId as CorePaneId, VOLUME_PANE};

use super::ChartView;

impl ChartView {
    /// Installs the core annotations as logical-coordinate overlays, one layer
    /// per pane.
    ///
    /// Rebuilds the layers when the annotation revision, data revision or pane
    /// set changes; the plugin recomputes its coordinates every frame, so pan,
    /// zoom and prepends need no new layer. Returns whether the layers were
    /// rebuilt.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the chart rejects the layer change.
    pub fn apply_annotations(
        &mut self,
        annotations: &[Annotation],
        revision: u64,
        data_revision: u64,
    ) -> Result<bool, Error> {
        let key = (
            revision,
            data_revision,
            self.chart.panes().collect::<Vec<PaneId>>(),
        );
        if self.annotations_revision.as_ref() == Some(&key) {
            return Ok(false);
        }
        for id in self.annotations_layers.drain(..) {
            // A pane removal also drops its layers.
            let _ = self.chart.remove_layer(id);
        }
        if !annotations.is_empty() {
            let main = self.chart.main_pane();
            let volume = self.volume_pane;
            let bottom = key.2.last().copied();
            for &pane in &key.2 {
                let logical = if pane == main {
                    Some(PRIMARY_PANE)
                } else if Some(pane) == volume {
                    Some(VOLUME_PANE)
                } else {
                    None
                };
                let id = self.chart.add_layer(
                    Some(pane),
                    Box::new(AnnotationOverlay {
                        items: annotations.to_vec(),
                        pane: logical,
                        zone_label: pane == main,
                        vertical_labels: Some(pane) == bottom,
                    }),
                )?;
                self.annotations_layers.push(id);
            }
        }
        self.annotations_revision = Some(key);
        Ok(true)
    }
}

/// Overlay drawing the core annotations in logical coordinates.
struct AnnotationOverlay {
    items: Vec<Annotation>,
    /// Logical pane this overlay draws in; `None` for unmapped extra panes.
    pane: Option<CorePaneId>,
    /// Zone labels belong to the primary pane only.
    zone_label: bool,
    /// Vertical line labels sit above the time axis under the bottom-most
    /// pane only.
    vertical_labels: bool,
}

/// Vendor dash pattern for a core line style.
pub(super) fn line_dash(style: LineStyle) -> LineDash {
    match style {
        LineStyle::Solid => LineDash::Solid,
        LineStyle::Dashed => LineDash::Dashed,
        LineStyle::Dotted => LineDash::Dotted,
    }
}

impl LayerPlugin for AnnotationOverlay {
    fn position(&self) -> LayerPosition {
        LayerPosition::AboveSeries
    }

    fn build(&self, ctx: &LayerCtx<'_>, out: &mut FrameBuilder<'_>) {
        let Some(coords) = ctx.coords() else {
            return;
        };
        let plot = coords.plot();
        let font = ctx.font(Css(12.0));
        // The plot's label plates use half its 6 px axis padding.
        let pad = ctx.px(Css(3.0)).0;
        let stroke = StrokeStyle {
            width: ctx.px(Css(1.0)),
            color: crate::theme::GRUVBOX_DARK.annotation,
            dash: LineDash::Solid,
        };
        let label_color = crate::theme::GRUVBOX_DARK.canvas;

        for item in &self.items {
            match item {
                Annotation::VerticalLine { x, label } => {
                    let Some(xp) = anchor_ms(x).and_then(|ms| coords.x_of(ms)) else {
                        continue;
                    };
                    if xp < plot.x || xp > plot.right() {
                        continue;
                    }
                    out.line(
                        PointPx { x: xp, y: plot.y },
                        PointPx {
                            x: xp,
                            y: plot.bottom(),
                        },
                        stroke,
                    );
                    if self.vertical_labels
                        && let Some(label) = label
                    {
                        let line_h = ctx.line_height(font);
                        let h = line_h + 2.0 * pad;
                        let w = ctx.text_width(label, font) + 2.0 * pad;
                        let cx = inside_x(plot, w * 0.5, xp);
                        // The plate touches the bottom edge of the plot.
                        let cy = inside_y(plot, h * 0.5, plot.bottom() - h * 0.5);
                        out.rect(
                            RectPx {
                                x: cx - w * 0.5,
                                y: cy - h * 0.5,
                                w,
                                h,
                            },
                            stroke.color,
                        );
                        out.text(
                            PointPx { x: cx, y: cy },
                            label,
                            Label {
                                font,
                                color: label_color,
                                align: TextAlign::Center,
                                bg: None,
                            },
                        );
                    }
                }
                Annotation::HorizontalLine {
                    y,
                    label,
                    pane: target,
                    ..
                } => {
                    if self.pane != Some(target.unwrap_or(PRIMARY_PANE)) {
                        continue;
                    }
                    let Some(yp) = coords.y_of(*y) else {
                        continue;
                    };
                    if yp < plot.y || yp > plot.bottom() {
                        continue;
                    }
                    out.line(
                        PointPx { x: plot.x, y: yp },
                        PointPx {
                            x: plot.right(),
                            y: yp,
                        },
                        stroke,
                    );
                    if let Some(label) = label {
                        let line_h = ctx.line_height(font);
                        let h = line_h + 2.0 * pad;
                        let w = ctx.text_width(label, font) + 2.0 * pad;
                        let cy = inside_y(plot, h * 0.5, yp);
                        // The plate touches the right edge of the plot.
                        let plate_x = (plot.right() - w).max(plot.x);
                        out.rect(
                            RectPx {
                                x: plate_x,
                                y: cy - h * 0.5,
                                w,
                                h,
                            },
                            stroke.color,
                        );
                        out.text(
                            PointPx {
                                x: plate_x + w - pad,
                                y: cy,
                            },
                            label,
                            Label {
                                font,
                                color: label_color,
                                align: TextAlign::Right,
                                bg: None,
                            },
                        );
                    }
                }
                Annotation::Zone { x1, x2, label } => {
                    let (Some(a), Some(b)) = (
                        anchor_ms(x1).and_then(|ms| coords.x_of(ms)),
                        anchor_ms(x2).and_then(|ms| coords.x_of(ms)),
                    ) else {
                        continue;
                    };
                    let (lo, hi) = (a.min(b), a.max(b));
                    if hi < plot.x || lo > plot.right() {
                        continue;
                    }
                    let left = lo.max(plot.x);
                    let right = hi.min(plot.right());
                    out.rect(
                        RectPx {
                            x: left,
                            y: plot.y,
                            w: (right - left).max(0.0),
                            h: plot.h,
                        },
                        stroke.color.with_alpha(0x1F),
                    );
                    if self.zone_label
                        && let Some(label) = label
                    {
                        let line_h = ctx.line_height(font);
                        let text_w = ctx.text_width(label, font);
                        let zone_w = right - left;
                        // A zone too narrow for the padded label centres it over
                        // the band; otherwise it sits at the left with a pad.
                        let (x, align) = if text_w + 2.0 * pad > zone_w {
                            (
                                inside_x(plot, text_w * 0.5, (left + right) * 0.5),
                                TextAlign::Center,
                            )
                        } else {
                            let x = (left + pad)
                                .min(plot.right() - text_w - pad)
                                .max(plot.x + pad);
                            (x, TextAlign::Left)
                        };
                        let y = inside_y(plot, line_h * 0.5, plot.y + pad + line_h * 0.5);
                        out.text(
                            PointPx { x, y },
                            label,
                            Label {
                                font,
                                color: stroke.color,
                                align,
                                bg: None,
                            },
                        );
                    }
                }
            }
        }
    }
}

/// Milliseconds for a logical X anchor; `None` for categories (the chart has
/// no category slots).
fn anchor_ms(anchor: &Anchor) -> Option<i64> {
    match anchor {
        Anchor::Timestamp(seconds) => Some(*seconds * 1000),
        Anchor::Continuous(x) => Some((*x * 1000.0).round() as i64),
        Anchor::Category(_) => None,
    }
}

/// Keeps a centred label inside `plot`.
fn inside_x(plot: RectPx, half_w: f32, x: f32) -> f32 {
    let min = plot.x + half_w;
    let max = (plot.right() - half_w).max(min);
    x.clamp(min, max)
}

/// Keeps a centred label inside `plot`.
fn inside_y(plot: RectPx, half_h: f32, y: f32) -> f32 {
    let min = plot.y + half_h;
    let max = (plot.bottom() - half_h).max(min);
    y.clamp(min, max)
}
