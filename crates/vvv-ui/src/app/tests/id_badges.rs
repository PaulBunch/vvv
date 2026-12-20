// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! View and pane ID badge tests.

use eframe::egui;

use vvv_chart::theme::GRUVBOX_DARK;

use crate::app::id_badges::id_badges;
use crate::app::render::view_rects;
use crate::theme;

use super::support::{open_series_fixture, quote, test_app};

fn walk_shape(shape: &egui::Shape, visit: &mut dyn FnMut(&egui::Shape)) {
    visit(shape);
    if let egui::Shape::Vec(inner) = shape {
        for shape in inner {
            walk_shape(shape, visit);
        }
    }
}

fn badge_plates(output: &egui::FullOutput) -> Vec<egui::Rect> {
    let fill = theme::color(GRUVBOX_DARK.card);
    let mut plates = Vec::new();
    for clipped in &output.shapes {
        walk_shape(&clipped.shape, &mut |shape| {
            if let egui::Shape::Rect(rect) = shape
                && rect.fill == fill
            {
                plates.push(rect.rect);
            }
        });
    }
    plates
}

fn border_sides(output: &egui::FullOutput, plate: egui::Rect) -> (bool, bool) {
    let border = theme::color(GRUVBOX_DARK.separator);
    let mut left = false;
    let mut bottom = false;
    for clipped in &output.shapes {
        walk_shape(&clipped.shape, &mut |shape| {
            if let egui::Shape::LineSegment { points, stroke } = shape
                && stroke.color == border
                && stroke.width > 0.0
            {
                let [a, b] = points;
                if (a.x - b.x).abs() < 0.01 && (a.x - (plate.left() + 0.5)).abs() < 0.01 {
                    left = true;
                }
                if (a.y - b.y).abs() < 0.01 && (a.y - (plate.bottom() - 0.5)).abs() < 0.01 {
                    bottom = true;
                }
            }
        });
    }
    (left, bottom)
}

fn badge_texts(output: &egui::FullOutput) -> Vec<(egui::Pos2, String, egui::Color32)> {
    let mut texts = Vec::new();
    for clipped in &output.shapes {
        walk_shape(&clipped.shape, &mut |shape| {
            if let egui::Shape::Text(text) = shape {
                let label = text.galley.text();
                if label.starts_with("v:") || label.starts_with("b:") {
                    let color = text
                        .galley
                        .job
                        .sections
                        .first()
                        .map_or(egui::Color32::PLACEHOLDER, |section| section.format.color);
                    texts.push((text.pos, label.to_owned(), color));
                }
            }
        });
    }
    texts
}

fn screen_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0))
}

fn raw_input() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(screen_rect()),
        ..egui::RawInput::default()
    }
}

#[test]
fn id_badges_hide_when_inactive_and_label_single_view() {
    let mut app = test_app();
    app.run_line("view-open");
    let view = app.core.focus_path().view.expect("view");
    let view_rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(300.0, 200.0));
    let rects = [(view, view_rect)];
    assert!(id_badges(&app.core, &rects, &app.surfaces, false).is_empty());
    let badges = id_badges(&app.core, &rects, &app.surfaces, true);
    assert_eq!(badges.len(), 1);
    assert_eq!(badges[0].text, format!("v:{}", view.get()));
    assert_eq!(badges[0].rect, view_rect);
}

#[test]
fn id_badges_label_each_pane_of_a_chart_view() {
    let mut app = test_app();
    let path = format!(
        "{}/../vvv-core/tests/fixtures/ohlc.csv",
        env!("CARGO_MANIFEST_DIR")
    );
    app.run_line(&format!(
        "open {} ohlc=open,high,low,close volume=volume",
        quote(&path)
    ));
    app.run_line("series-style volume=pane");
    let view = app.core.focus_path().view.expect("view");

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut output = ctx.run_ui(raw_input(), |ui| app.chart_panel(ui));
    output.textures_delta.clear();

    let rects = view_rects(&app.core, screen_rect());
    let view_rect = rects
        .iter()
        .find(|(id, _)| *id == view)
        .map(|(_, rect)| *rect)
        .expect("view rect");
    let badges = id_badges(&app.core, &rects, &app.surfaces, true);
    assert_eq!(badges.len(), 2, "{badges:?}");
    assert_eq!(badges[0].text, format!("v:{} p:1", view.get()));
    assert_eq!(badges[1].text, format!("v:{} p:2", view.get()));
    assert!(badges[0].rect.bottom() <= badges[1].rect.top() + 0.01);
    assert!(
        (badges[0].rect.top() - view_rect.top()).abs() < 0.01,
        "primary pane target is not flush with the view top"
    );
    assert!(badges[1].rect.top() > badges[0].rect.top());
    for badge in &badges {
        assert!(badge.rect.width() > 0.0 && badge.rect.height() > 0.0);
        assert!((badge.rect.left() - view_rect.left()).abs() < 0.01);
        assert!((badge.rect.right() - view_rect.right()).abs() < 0.01);
        assert!(badge.rect.bottom() <= view_rect.bottom() + 0.01);
    }

    app.prompt.activate();
    let mut active = ctx.run_ui(raw_input(), |ui| app.chart_panel(ui));
    active.textures_delta.clear();
    let plates = badge_plates(&active);
    assert_eq!(plates.len(), 2, "pane badges were not painted");
    for (plate, badge) in plates.iter().zip(&badges) {
        assert!(
            (plate.right() - view_rect.right()).abs() < 0.01,
            "pane badge right edge {} differs from view right {}",
            plate.right(),
            view_rect.right()
        );
        assert!((plate.top() - badge.rect.top()).abs() < 0.01);
    }
}

#[test]
fn chart_panel_paints_id_badges_only_while_prompt_is_active() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    let view = app.core.focus_path().view.expect("view");
    let expected = format!("v:{}", view.get());
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let view_rect = view_rects(&app.core, screen_rect())
        .into_iter()
        .find(|(id, _)| *id == view)
        .map(|(_, rect)| rect)
        .expect("view rect");

    let mut idle = ctx.run_ui(raw_input(), |ui| app.chart_panel(ui));
    idle.textures_delta.clear();
    assert!(badge_plates(&idle).is_empty());
    assert!(badge_texts(&idle).is_empty());

    app.prompt.activate();
    let mut active = ctx.run_ui(raw_input(), |ui| app.chart_panel(ui));
    active.textures_delta.clear();
    let plates = badge_plates(&active);
    assert_eq!(plates.len(), 1);
    let plate = plates[0];
    assert!((plate.right() - view_rect.right()).abs() < 0.01);
    assert!((plate.top() - view_rect.top()).abs() < 0.01);
    assert!(plate.left() >= view_rect.left() - 0.01);
    assert!(plate.bottom() <= view_rect.bottom() + 0.01);
    let (left, bottom) = border_sides(&active, plate);
    assert!(left && bottom, "badge frame is missing left/bottom borders");

    let texts = badge_texts(&active);
    let text_color = theme::color(GRUVBOX_DARK.card_text);
    let (pos, _, color) = texts
        .iter()
        .find(|(_, label, _)| label == &expected)
        .expect("badge text missing");
    assert_eq!(*color, text_color);
    assert!(pos.x > view_rect.center().x && pos.y < view_rect.center().y);
}

#[test]
fn id_badges_prefix_branch_for_split_views() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    let one = app.core.focus_path().view.expect("view one");
    app.run_line("view-open split=bottom");
    let two = app.core.focus_path().view.expect("view two");

    let rects = view_rects(&app.core, screen_rect());
    let badges = id_badges(&app.core, &rects, &app.surfaces, true);
    assert_eq!(badges.len(), 2, "{badges:?}");
    assert_eq!(badges[0].text, format!("b:1 v:{}", one.get()));
    assert_eq!(badges[1].text, format!("b:1 v:{}", two.get()));
}

#[test]
fn id_badges_use_nested_branch_id_for_nested_split() {
    let mut app = test_app();
    open_series_fixture(&mut app.core, &mut app.status);
    let one = app.core.focus_path().view.expect("view one");
    app.run_line("view-open split=right");
    let two = app.core.focus_path().view.expect("view two");
    app.run_line("view-open split=bottom");
    let three = app.core.focus_path().view.expect("view three");

    let rects = view_rects(&app.core, screen_rect());
    let badges = id_badges(&app.core, &rects, &app.surfaces, true);
    assert_eq!(badges.len(), 3, "{badges:?}");
    assert_eq!(badges[0].text, format!("b:1 v:{}", one.get()));
    assert_eq!(badges[1].text, format!("b:2 v:{}", two.get()));
    assert_eq!(badges[2].text, format!("b:2 v:{}", three.get()));
}

#[test]
fn id_badges_prefix_branch_for_multi_pane_chart_view() {
    let mut app = test_app();
    let path = format!(
        "{}/../vvv-core/tests/fixtures/ohlc.csv",
        env!("CARGO_MANIFEST_DIR")
    );
    app.run_line(&format!(
        "open {} ohlc=open,high,low,close volume=volume",
        quote(&path)
    ));
    app.run_line("series-style volume=pane");
    let chart = app.core.focus_path().view.expect("chart view");
    app.run_line("view-open split=bottom");
    let empty = app.core.focus_path().view.expect("empty view");

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut output = ctx.run_ui(raw_input(), |ui| app.chart_panel(ui));
    output.textures_delta.clear();

    let rects = view_rects(&app.core, screen_rect());
    let badges = id_badges(&app.core, &rects, &app.surfaces, true);
    assert_eq!(badges.len(), 3, "{badges:?}");
    assert_eq!(badges[0].text, format!("b:1 v:{} p:1", chart.get()));
    assert_eq!(badges[1].text, format!("b:1 v:{} p:2", chart.get()));
    assert_eq!(badges[2].text, format!("b:1 v:{}", empty.get()));

    app.prompt.activate();
    let mut active = ctx.run_ui(raw_input(), |ui| app.chart_panel(ui));
    active.textures_delta.clear();
    let texts = badge_texts(&active);
    for badge in &badges {
        assert!(
            texts.iter().any(|(_, label, _)| label == &badge.text),
            "painted badge `{}` missing",
            badge.text
        );
    }
}

#[test]
fn table_view_gets_an_id_badge_while_prompt_is_active() {
    let mut app = test_app();
    let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
    app.run_line(&format!("open {}", quote(&path)));
    let view = app.core.focus_path().view.expect("table view");
    let rects = view_rects(&app.core, screen_rect());
    let table_rect = rects
        .iter()
        .find(|(id, _)| *id == view)
        .map(|(_, rect)| *rect)
        .expect("table rect");
    let badges = id_badges(&app.core, &rects, &app.surfaces, true);
    assert_eq!(badges.len(), 1);
    assert_eq!(badges[0].text, format!("v:{}", view.get()));
    assert_eq!(badges[0].rect, table_rect);

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    app.prompt.activate();
    let mut output = ctx.run_ui(raw_input(), |ui| app.chart_panel(ui));
    output.textures_delta.clear();
    let texts = badge_texts(&output);
    let expected = format!("v:{}", view.get());
    let (pos, _, _) = texts
        .iter()
        .find(|(_, label, _)| label == &expected)
        .expect("table badge text missing");
    assert!(pos.x > table_rect.center().x && pos.y < table_rect.center().y);
    let plates = badge_plates(&output);
    assert!(
        plates.iter().any(|plate| {
            (plate.right() - table_rect.right()).abs() < 0.01
                && (plate.top() - table_rect.top()).abs() < 0.01
        }),
        "table badge plate not pinned to the cell top-right"
    );
}
