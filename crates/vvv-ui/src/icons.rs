// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-FileCopyrightText: Cole Bemis 2013-2022 (portions of Lucide, as part of Feather)
// SPDX-FileCopyrightText: Lucide Contributors 2022
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: ISC
//
// Icon geometry redrawn from Lucide (ISC) references used by Zed.
// See NOTICE and REUSE.toml for upstream attribution.

//! Icons drawn with [`egui::Painter`] from the Lucide 16x16 stroke references
//! in `trash/ui/icons/`; no SVG rasteriser dependency.
//!
//! Geometry is authored in the 16x16 viewBox (stroke `1.2`, round caps) and
//! scaled to the requested square, so an icon stays crisp at any point size.

use eframe::egui;

/// Lucide "search": a lens with a `10%` fill and a handle.
pub fn search(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let scale = rect.width() / 16.0;
    let center = point(rect, scale, 7.310_34, 7.310_34);
    let lens = 4.310_34 * scale;
    // Blueprint `opacity="0.1"` softened to match Zed's rendered lens over the
    // window surface.
    painter.circle_filled(
        center,
        lens,
        egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 58),
    );
    painter.circle_stroke(center, lens, stroke(scale, color));
    painter.line_segment(
        [
            point(rect, scale, 10.413_8, 10.413_8),
            point(rect, scale, 13.0, 13.0),
        ],
        stroke(scale, color),
    );
}

/// Lucide "eye": a lens outline with a pupil.
pub fn eye(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let scale = rect.width() / 16.0;
    let stroke = stroke(scale, color);
    // Two cubic half-lens curves through the eye corners at `(1.375, 8)` and
    // `(14.625, 8)`; the controls mirror the Lucide 24px arcs.
    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
        [
            point(rect, scale, 1.375, 8.0),
            point(rect, scale, 4.2, 2.1),
            point(rect, scale, 11.8, 2.1),
            point(rect, scale, 14.625, 8.0),
        ],
        false,
        egui::Color32::TRANSPARENT,
        stroke,
    ));
    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
        [
            point(rect, scale, 14.625, 8.0),
            point(rect, scale, 11.8, 13.9),
            point(rect, scale, 4.2, 13.9),
            point(rect, scale, 1.375, 8.0),
        ],
        false,
        egui::Color32::TRANSPARENT,
        stroke,
    ));
    painter.circle_stroke(point(rect, scale, 8.0, 8.0), 2.0 * scale, stroke);
}

/// Lucide "x": two crossing strokes.
pub fn close(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let scale = rect.width() / 16.0;
    let stroke = stroke(scale, color);
    painter.line_segment(
        [
            point(rect, scale, 4.705_81, 4.5),
            point(rect, scale, 11.294, 11.5),
        ],
        stroke,
    );
    painter.line_segment(
        [
            point(rect, scale, 11.294, 4.5),
            point(rect, scale, 4.705_81, 11.5),
        ],
        stroke,
    );
}

/// Lucide "check": a two-segment tick.
pub fn check(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let scale = rect.width() / 16.0;
    let stroke = stroke(scale, color);
    painter.line_segment(
        [
            point(rect, scale, 4.625, 8.981_21),
            point(rect, scale, 7.034_02, 10.771_4),
        ],
        stroke,
    );
    painter.line_segment(
        [
            point(rect, scale, 7.034_02, 10.771_4),
            point(rect, scale, 11.343_7, 4.759_89),
        ],
        stroke,
    );
}

fn point(rect: egui::Rect, scale: f32, x: f32, y: f32) -> egui::Pos2 {
    egui::pos2(rect.left() + x * scale, rect.top() + y * scale)
}

fn stroke(scale: f32, color: egui::Color32) -> egui::Stroke {
    egui::Stroke::new(1.2 * scale, color)
}
