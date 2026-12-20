// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;

use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn simple_csv_open() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/simple.csv")
        .display()
        .to_string()
        .replace('\\', "\\\\");
    format!("open \"{path}\" x=x y=y")
}

#[test]
fn default_state_is_empty() {
    let state = CoreState::new();
    assert_eq!(state.series_count(), 0);
    assert_eq!(state.point_count(), 0);
    assert!(state.dataset_path().is_none());
    assert!(state.series().is_none());
    assert!(state.axis_kind().is_none());
    assert!(state.domain_key().is_none());
    assert!(state.data_range().is_none());
    assert!(state.annotations().is_empty());
    assert_eq!(state.viewport(), Viewport::default());
    assert_eq!(state.chart_style(), ChartStyle::default());
    assert_eq!(state.generation(), 0);
    assert_eq!(state.data_generation(), 0);
    assert_eq!(state.presentation_revision(), 0);
    assert_eq!(state.viewport_revision(), 0);
    assert_eq!(state.annotations_generation(), 0);
}

#[test]
fn set_chart_style_bumps_the_presentation_revision() {
    let mut state = CoreState::new();
    state.create_view();
    let side = AxisStyle {
        visible: Some(false),
        line_visible: Some(true),
        grid: Some(false),
    };
    let style = ChartStyle {
        x: side,
        left: side,
        right: side,
        ..ChartStyle::default()
    };
    state.set_chart_style(style);
    assert_eq!(state.chart_style(), style);
    assert_eq!(state.presentation_revision(), 1);

    state.set_chart_style(ChartStyle::default());
    assert_eq!(state.chart_style(), ChartStyle::default());
    assert_eq!(state.presentation_revision(), 2);
}

#[test]
fn set_series_presentation_bumps_only_for_a_valid_index() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&simple_csv_open())?;
    let revision = state.presentation_revision();
    let presentation = Presentation {
        mark: MarkKind::Bars,
        ..Presentation::default()
    };

    assert!(state.set_series_presentation(0, presentation.clone()));
    assert_eq!(state.presentation_revision(), revision + 1);
    assert_eq!(
        state
            .data()
            .and_then(|data| data.series.first())
            .map(|named| &named.presentation),
        Some(&presentation)
    );

    assert!(!state.set_series_presentation(9, Presentation::default()));
    assert_eq!(state.presentation_revision(), revision + 1);
    Ok(())
}

#[test]
fn successful_open_bumps_the_presentation_revision() -> TestResult {
    let mut state = CoreState::new();
    assert_eq!(state.presentation_revision(), 0);
    state.execute(&simple_csv_open())?;
    assert_eq!(state.presentation_revision(), 1);
    Ok(())
}

#[test]
fn failed_open_keeps_the_presentation_revision() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&simple_csv_open())?;
    let revision = state.presentation_revision();
    let missing = std::env::temp_dir().join(format!(
        "vvv-missing-presentation-{}.csv",
        std::process::id()
    ));

    assert!(
        state
            .execute(&format!("open \"{}\"", missing.display()))
            .is_err()
    );
    assert_eq!(state.presentation_revision(), revision);
    assert_eq!(state.series_count(), 1);
    Ok(())
}

#[test]
fn table_parts_share_the_search_string() -> TestResult {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/simple.csv");
    let mut state = CoreState::new();
    state.execute(&format!("open \"{}\"", path.display()))?;
    let view = state.focus_path().view.ok_or("table view")?;
    assert_eq!(
        state.view_table_for(view).map(|s| s.search.as_str()),
        Some("")
    );

    state.set_table_search_for(view, "open high");
    let (_, _, query) = state.table_parts_for(view).ok_or("table parts")?;
    assert_eq!(query, "open high", "the UI edits the core value");
    query.push('!');
    assert_eq!(
        state
            .view_table_for(view)
            .map(|table| table.search.as_str()),
        Some("open high!"),
        "edits write back"
    );

    state.set_table_search_for(view, "");
    let (_, _, query) = state.table_parts_for(view).ok_or("table parts")?;
    assert!(query.is_empty(), "clearing the command clears the search");
    Ok(())
}

#[test]
fn axis_kind_round_trips_through_its_token() {
    for kind in [
        AxisKind::ContinuousNumeric,
        AxisKind::ContinuousDateTime,
        AxisKind::DiscreteIndexed,
        AxisKind::Xy,
        AxisKind::Categorical,
    ] {
        assert_eq!(AxisKind::from_token(kind.as_str()), Some(kind));
        assert_eq!(AxisKind::from_token(&kind.to_string()), Some(kind));
    }
    assert_eq!(AxisKind::from_token("unknown"), None);
}

#[test]
fn anchor_round_trips_through_its_token() {
    for anchor in [
        Anchor::Continuous(1.5),
        Anchor::Timestamp(1_704_153_600),
        Anchor::Category("Q1: north".to_string()),
    ] {
        assert_eq!(Anchor::from_token(&anchor.to_token()), Some(anchor.clone()));
    }
    assert_eq!(Anchor::from_token("q:1"), None);
}

#[test]
fn series_bounds_cover_all_points() {
    let series = Series::new(
        vec![
            Point { x: 2.0, y: -1.0 },
            Point { x: -3.0, y: 4.0 },
            Point { x: 0.0, y: 1.0 },
        ],
        AxisKind::ContinuousNumeric,
        KeyKind::Number,
    );
    assert_eq!(series.len(), 3);
    assert!(!series.is_empty());
    assert_eq!(series.axis_kind(), AxisKind::ContinuousNumeric);
    assert_eq!(series.domain_key(), KeyKind::Number);
    assert_eq!(
        series.bounds(),
        Some(Viewport {
            x_min: -3.0,
            x_max: 2.0,
            y_min: -1.0,
            y_max: 4.0,
        })
    );
    assert!(
        Series::new(Vec::new(), AxisKind::Xy, KeyKind::Number)
            .bounds()
            .is_none()
    );
}

#[test]
fn with_ohlc_projects_close_and_bounds() {
    let bars = OhlcBars {
        time: vec![100.0, 200.0],
        open: vec![10.0, 20.0],
        high: vec![15.0, 25.0],
        low: vec![8.0, 18.0],
        close: vec![12.0, 22.0],
        volume: None,
    };
    let series = Series::with_ohlc(bars);
    assert_eq!(series.len(), 2);
    assert!(!series.is_empty());
    assert!(series.is_ohlc());
    assert_eq!(series.axis_kind(), AxisKind::ContinuousDateTime);
    assert_eq!(series.domain_key(), KeyKind::Timestamp);
    assert!(series.categories().is_empty());
    assert_eq!(
        series.points(),
        [Point { x: 100.0, y: 12.0 }, Point { x: 200.0, y: 22.0 },]
    );
    assert_eq!(
        series.bounds(),
        Some(Viewport {
            x_min: 100.0,
            x_max: 200.0,
            y_min: 8.0,
            y_max: 25.0,
        })
    );
    assert!(Series::with_ohlc(OhlcBars::default()).bounds().is_none());
}

#[test]
fn categorical_bounds_cover_full_slots() {
    let series = Series::with_categories(
        vec![Point { x: 0.0, y: 1.0 }, Point { x: 1.0, y: 2.0 }],
        AxisKind::Categorical,
        KeyKind::Category,
        vec!["B".to_string(), "A".to_string()],
    );
    assert_eq!(
        series.bounds(),
        Some(Viewport {
            x_min: 0.0,
            x_max: 2.0,
            y_min: 1.0,
            y_max: 2.0,
        })
    );
}

#[test]
fn annotation_anchors_survive_viewport_change() -> TestResult {
    let dataset = std::env::temp_dir().join(format!("vvv-anchors-{}.csv", std::process::id()));
    std::fs::write(&dataset, "x,close\n5,1\n6,2\n")?;
    let mut state = CoreState::new();
    state.execute(&format!("open \"{}\" x=x y=close", dataset.display()))?;
    let _ = std::fs::remove_file(&dataset);
    state.execute("vline 5 label=entry")?;
    state.execute("zone 5 6")?;
    let anchors = state.annotations().to_vec();
    assert_eq!(
        anchors,
        [
            Annotation::VerticalLine {
                x: Anchor::Continuous(5.0),
                label: Some("entry".to_string()),
            },
            Annotation::Zone {
                x1: Anchor::Continuous(5.0),
                x2: Anchor::Continuous(6.0),
                label: None,
            },
        ]
    );

    state.execute("range 4 7")?;
    assert_eq!(state.annotations(), anchors.as_slice());
    Ok(())
}
