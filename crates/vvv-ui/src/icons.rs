// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-FileCopyrightText: Cole Bemis 2013-2022 (portions of Lucide, as part of Feather)
// SPDX-FileCopyrightText: Lucide Contributors 2022
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: ISC
//
// Icon geometry redrawn from Lucide (ISC) references used by Zed.
// See NOTICE and REUSE.toml for full upstream attribution.

//! Icons drawn with [`egui::Painter`] from the Lucide 16x16 stroke references
//! in `trash/ui/icons/`; no SVG rasteriser dependency.
//!
//! Geometry is authored in the 16x16 viewBox (stroke `1.2`, round caps) and
//! scaled to the requested square. The reference set already defines its own
//! size hierarchy (the eye is widest, search next, close/check smaller), so the
//! icons are reproduced 1:1 instead of being normalised to one optical box.

use eframe::egui;

/// Shared stroke width in viewBox units.
const STROKE: f32 = 1.2;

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

/// Cubic segments of the reference eye outline: `[control, control, end]`.
/// The path starts at `(2.0375, 8.2088)` and closes back onto that point.
const EYE_LENS: [[(f32, f32); 3]; 10] = [
    [
        (1.987_5, 8.074_09),
        (1.987_5, 7.925_92),
        (2.037_5, 7.791_22),
    ],
    [
        (2.524_5, 6.610_39),
        (3.351_14, 5.600_76),
        (4.412_64, 4.890_31),
    ],
    [
        (5.474_14, 4.179_86),
        (6.722_68, 3.800_6),
        (7.999_99, 3.800_6),
    ],
    [
        (9.277_3, 3.800_6),
        (10.525_8, 4.179_86),
        (11.587_3, 4.890_31),
    ],
    [
        (12.648_8, 5.600_76),
        (13.475_5, 6.610_39),
        (13.962_5, 7.791_22),
    ],
    [
        (14.012_5, 7.925_92),
        (14.012_5, 8.074_09),
        (13.962_5, 8.208_8),
    ],
    [
        (13.475_5, 9.389_62),
        (12.648_8, 10.399_3),
        (11.587_3, 11.109_7),
    ],
    [
        (10.525_8, 11.820_2),
        (9.277_3, 12.199_4),
        (7.999_99, 12.199_4),
    ],
    [
        (6.722_68, 12.199_4),
        (5.474_14, 11.820_2),
        (4.412_64, 11.109_7),
    ],
    [
        (3.351_14, 10.399_3),
        (2.524_5, 9.389_62),
        (2.037_5, 8.208_8),
    ],
];

/// Lucide "eye": the reference lens outline and its `1.8` unit pupil.
pub fn eye(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let scale = rect.width() / 16.0;
    let stroke = stroke(scale, color);
    let mut start = (2.037_5, 8.208_8);
    for [c1, c2, end] in EYE_LENS {
        cubic(painter, rect, scale, [start, c1, c2, end], stroke);
        start = end;
    }
    painter.circle_stroke(point(rect, scale, 8.0, 8.0), 1.8 * scale, stroke);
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

fn cubic(
    painter: &egui::Painter,
    rect: egui::Rect,
    scale: f32,
    points: [(f32, f32); 4],
    stroke: egui::Stroke,
) {
    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
        points.map(|(x, y)| point(rect, scale, x, y)),
        false,
        egui::Color32::TRANSPARENT,
        stroke,
    ));
}

fn point(rect: egui::Rect, scale: f32, x: f32, y: f32) -> egui::Pos2 {
    egui::pos2(rect.left() + x * scale, rect.top() + y * scale)
}

fn stroke(scale: f32, color: egui::Color32) -> egui::Stroke {
    egui::Stroke::new(STROKE * scale, color)
}

#[cfg(test)]
mod tests {
    use super::*;

    type IconDraw = fn(&egui::Painter, egui::Rect, egui::Color32);

    fn rendered_bounds(ctx: &egui::Context, draw: IconDraw, rect: egui::Rect) -> egui::Rect {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(300.0, 300.0),
            )),
            ..egui::RawInput::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            draw(ui.painter(), rect, egui::Color32::WHITE);
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .map(|clipped| clipped.shape.visual_bounding_rect())
            .reduce(|a, b| a.union(b))
            .expect("icon painted nothing")
    }

    #[test]
    fn icons_stay_inside_their_rect() {
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(14.0, 14.0));
        let draws: [(&str, IconDraw); 4] = [
            ("search", search),
            ("eye", eye),
            ("close", close),
            ("check", check),
        ];
        for (name, draw) in draws {
            let bounds = rendered_bounds(&ctx, draw, rect);
            assert!(
                rect.expand(0.01).contains_rect(bounds),
                "{name} escaped {rect:?}: {bounds:?}"
            );
        }
    }

    #[test]
    fn icons_match_the_reference_ink_boxes() {
        // Rendered at `16 px`, so bounds are in viewBox units. Stroke included.
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(16.0, 16.0));
        let cases: [(&str, IconDraw, [f32; 4]); 4] = [
            ("search", search, [2.4, 2.4, 13.6, 13.6]),
            ("eye", eye, [1.4, 3.2, 14.6, 12.8]),
            ("close", close, [4.105_81, 3.9, 11.894, 12.1]),
            ("check", check, [4.025, 4.159_89, 11.943_7, 11.371_4]),
        ];
        for (name, draw, [min_x, min_y, max_x, max_y]) in cases {
            let bounds = rendered_bounds(&ctx, draw, rect);
            for (edge, got, want) in [
                ("min.x", bounds.min.x, min_x),
                ("min.y", bounds.min.y, min_y),
                ("max.x", bounds.max.x, max_x),
                ("max.y", bounds.max.y, max_y),
            ] {
                assert!(
                    (got - want).abs() < 0.05,
                    "{name} {edge}: {got} vs reference {want}"
                );
            }
        }
    }
}
