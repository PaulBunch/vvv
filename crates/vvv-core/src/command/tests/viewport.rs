// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Viewport navigation and X-coordinate tests.

use super::super::viewport::fitted;
use super::support::*;
use crate::*;

#[test]
fn viewport_commands_update_bounds() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    let output = state.execute("range 10 20")?;
    assert!(output.effects.viewport_dirty);
    assert_eq!(state.viewport().x_min, 10.0);
    assert_eq!(state.viewport().x_max, 20.0);

    state.execute("zoom 2")?;
    assert!((state.viewport().x_min - 12.5).abs() < 1e-9);
    assert!((state.viewport().x_max - 17.5).abs() < 1e-9);

    state.execute("pan 5 -3")?;
    assert!((state.viewport().x_min - 17.5).abs() < 1e-9);
    assert!((state.viewport().x_max - 22.5).abs() < 1e-9);
    assert_eq!(state.viewport().y_min, -3.0);
    assert_eq!(state.viewport().y_max, -2.0);
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);
    assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);

    state.execute("fit")?;
    assert_eq!(state.viewport(), Viewport::default());
    assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Auto);
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);
    Ok(())
}

#[test]
fn fit_fits_the_drawn_presentation() -> TestResult {
    let mut bars = open_chart_dataset("fit-bars", "x,a\n0,10\n1,20\n", "a")?;
    bars.execute("chart mark=bars base=100")?;
    let expected = bars
        .data()
        .and_then(Dataset::display_bounds)
        .ok_or("bars bounds")?;
    assert_eq!((expected.y_min, expected.y_max), (10.0, 100.0));
    bars.execute("fit")?;
    assert_eq!(bars.viewport(), fitted(expected));

    let mut stacked = open_chart_dataset("fit-stack", "x,a,b\n0,10,5\n1,20,15\n", "a,b")?;
    stacked.execute("chart series=1,2 mark=bars stack=total")?;
    let expected = stacked
        .data()
        .and_then(Dataset::display_bounds)
        .ok_or("stack bounds")?;
    assert_eq!((expected.y_min, expected.y_max), (0.0, 35.0));
    stacked.execute("fit")?;
    assert_eq!(stacked.viewport(), fitted(expected));
    Ok(())
}

#[test]
fn fit_ignores_hidden_series() -> TestResult {
    let mut state = open_chart_dataset("fit-hidden", "x,a,b\n0,1,-1000\n1,2,1000\n", "a,b")?;
    state.execute("chart series=b visible=false")?;
    let expected = state
        .data()
        .and_then(Dataset::display_bounds)
        .ok_or("bounds")?;
    assert_eq!((expected.y_min, expected.y_max), (1.0, 2.0));
    state.execute("fit")?;
    assert_eq!(state.viewport(), fitted(expected));
    Ok(())
}

#[test]
fn fit_axes_selector_marks_only_listed_axes_auto() -> TestResult {
    let mut state = open_chart_dataset("fit-selector", "x,a,b\n0,1,10\n1,2,20\n", "a,b")?;
    state.execute("range 1 2")?;
    state.execute("range 100 200 axis=left")?;
    state.execute("range 300 400 axis=right")?;
    assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Manual);
    assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Manual);
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);

    let output = state.execute("fit axes=left,right")?;
    assert!(output.effects.viewport_dirty);
    assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Manual);
    assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);
    assert!((state.axis_view(ViewAxis::Right).min - 0.43).abs() < 1e-9);
    assert!((state.axis_view(ViewAxis::Right).max - 20.57).abs() < 1e-9);

    state.execute("fit")?;
    assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Auto);
    assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);
    Ok(())
}

#[test]
fn range_zoom_and_pan_switch_only_the_target_axis_to_manual() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    state.execute("range 0 10 axis=right")?;
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);
    assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Auto);
    assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);

    state.execute("zoom 2 axis=left")?;
    assert!((state.axis_view(ViewAxis::Left).min - 0.25).abs() < 1e-9);
    assert!((state.axis_view(ViewAxis::Left).max - 0.75).abs() < 1e-9);
    assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Manual);
    // The earlier manual right range is untouched.
    assert_eq!(state.axis_view(ViewAxis::Right).min, 0.0);
    assert_eq!(state.axis_view(ViewAxis::Right).max, 10.0);

    state.execute("range 4 8")?;
    assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Manual);
    Ok(())
}

#[test]
fn pin_freezes_the_current_range_as_manual() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    state.execute("zoom 2")?;
    let before = state.axis_view(ViewAxis::X);
    assert_eq!(before.mode, ViewMode::Manual);
    state.execute("fit")?;
    assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Auto);
    let auto = state.axis_view(ViewAxis::X);

    let output = state.execute("pin")?;
    assert!(output.effects.viewport_dirty);
    let after = state.axis_view(ViewAxis::X);
    assert_eq!(after.mode, ViewMode::Manual);
    assert_eq!((after.min, after.max), (auto.min, auto.max));

    state.execute("range 2 8")?;
    state.execute("pin axis=right")?;
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);
    assert!(state.execute("pin extra").is_err());
    assert!(state.execute("pin mode=auto").is_err());
    assert!(state.execute("range-mode axis=x mode=auto").is_err());
    Ok(())
}

#[test]
fn pan_x_does_not_change_a_y_mode() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    state.execute("pan 5")?;
    assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Manual);
    assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);

    state.execute("pan 5 2 axis=left")?;
    assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Manual);
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);
    Ok(())
}

#[test]
fn axis_selectors_validate_arity_and_names() -> TestResult {
    let mut state = open_chart_dataset("axis-arity", "x,a\n0,1\n1,2\n", "a")?;
    assert!(state.execute("fit axes=left,right").is_ok());
    assert!(state.execute("fit axes=bottom,right").is_ok());
    assert!(state.execute("fit axes=x,y").is_ok());
    assert!(state.execute("fit axes=all").is_ok());
    assert!(state.execute("range 0 10 axis=right").is_ok());
    assert!(state.execute("range 0 10 axis=bottom").is_ok());
    assert!(state.execute("range 0 10 axis=x").is_ok());
    assert!(state.execute("zoom 2 axis=left").is_ok());
    assert!(state.execute("pan 1 2 axis=left").is_ok());
    assert!(
        state.execute("pin axis=y").is_err(),
        "generic y has two axes"
    );
    assert!(state.execute("range 0 10 axis=y").is_err());
    assert!(state.execute("range 0 10 axis=all").is_err());

    // Either `axis=` or `axes=`, never both, and unknown options fail.
    assert!(state.execute("fit axis=x axes=left").is_err());
    assert!(state.execute("range 0 1 axis=x axes=left").is_err());
    assert!(state.execute("range 0 1 mode=auto").is_err());
    // Unavailable/unknown axes are rejected by every selector.
    assert!(state.execute("range 0 1 axis=top").is_err());
    assert!(state.execute("fit axes=top").is_err());
    assert!(state.execute("range 0 1 axis=left2").is_err());
    assert!(state.execute("fit axes=left2").is_err());
    assert!(state.execute("fit axes=x,,right").is_err());
    // `axis=` is a single id, never a comma list.
    assert!(state.execute("zoom 2 axis=left,right").is_err());
    // A pan with `axis=` needs a `dy`.
    assert!(state.execute("pan 1 axis=right").is_err());
    assert!(state.execute("pan 1 2 axis=x").is_err());
    assert!(state.execute("pan 1 2 axis=bottom").is_err());
    Ok(())
}

#[test]
fn x_commands_accept_iso8601_on_a_timestamp_domain() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("timestamp.csv")))?;

    let output = state.execute("range 2024-01-02 2024-01-03")?;
    assert!(
        output.message.contains("2024-01-02T00:00:00Z"),
        "{}",
        output.message
    );
    let x = state.axis_view(ViewAxis::X);
    assert_eq!(x.mode, ViewMode::Manual);
    assert_eq!((x.min, x.max), (1_704_153_600.0, 1_704_240_000.0));

    state.execute("range 2024-01-02T00:00:00 2024-01-03T00:00:00")?;
    let x = state.axis_view(ViewAxis::X);
    assert_eq!((x.min, x.max), (1_704_153_600.0, 1_704_240_000.0));

    state.execute(r#"range "2024-01-02 03:04:05" "2024-01-03 03:04:05""#)?;
    let x = state.axis_view(ViewAxis::X);
    assert_eq!((x.min, x.max), (1_704_164_645.0, 1_704_251_045.0));

    // Pan accepts a duration on a timestamp X axis and reports it as one.
    state.execute("range 2024-01-02 2024-01-03")?;
    let output = state.execute("pan 1h")?;
    assert!(output.message.contains("dx=1h"), "{}", output.message);
    assert_eq!(state.axis_view(ViewAxis::X).min, 1_704_157_200.0);
    state.execute("pan 30m")?;
    assert_eq!(state.axis_view(ViewAxis::X).min, 1_704_159_000.0);
    let output = state.execute("pan -1d")?;
    assert!(output.message.contains("dx=-1d"), "{}", output.message);
    let x = state.axis_view(ViewAxis::X);
    assert_eq!((x.min, x.max), (1_704_072_600.0, 1_704_159_000.0));

    // A plain number is still seconds.
    state.execute("range 2024-01-02 2024-01-03")?;
    state.execute("pan 60")?;
    assert_eq!(state.axis_view(ViewAxis::X).min, 1_704_153_660.0);

    state.execute("vline 2024-01-02")?;
    state.execute("zone 2024-01-02 2024-01-03")?;
    assert_eq!(
        state.annotations(),
        [
            Annotation::VerticalLine {
                x: Anchor::Timestamp(1_704_153_600),
                label: None,
            },
            Annotation::Zone {
                x1: Anchor::Timestamp(1_704_153_600),
                x2: Anchor::Timestamp(1_704_240_000),
                label: None,
            },
        ]
    );

    let output = state.execute("status")?;
    assert!(
        output.message.contains("2024-01-02T00:00:00Z"),
        "{}",
        output.message
    );
    Ok(())
}

#[test]
fn pan_accepts_composite_durations_on_a_timestamp_axis() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("timestamp.csv")))?;
    for (delta, seconds) in [
        ("1d5h32m", 106_320.0),
        ("1d5m", 86_700.0),
        ("-2h30m", -9_000.0),
    ] {
        state.execute("range 2024-01-02 2024-01-03")?;
        let output = state.execute(&format!("pan {delta}"))?;
        assert!(
            output.message.contains(&format!("dx={delta}")),
            "`{delta}`: {}",
            output.message
        );
        assert_eq!(state.axis_view(ViewAxis::X).min, 1_704_153_600.0 + seconds);
    }
    Ok(())
}

#[test]
fn pan_rejects_a_duration_on_a_numeric_axis() -> TestResult {
    let mut state = open_chart_dataset("pan-numeric", "x,a\n0,1\n1,2\n", "a")?;
    state.execute("range 0 10")?;

    let error = state.execute("pan 1h").unwrap_err();
    assert_eq!(
        error.to_string(),
        "pan: invalid <dx> `1h`; expected a number"
    );

    // `range` uses the same numeric-coordinate rule.
    let error = state.execute("range 1h 2h").unwrap_err();
    assert_eq!(
        error.to_string(),
        "range: invalid <min> `1h`; expected a number"
    );
    Ok(())
}

#[test]
fn range_on_y_still_requires_numbers() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("timestamp.csv")))?;
    let before = state.view_state();

    let error = state
        .execute("range 2024-01-02 2024-01-03 axis=right")
        .unwrap_err();
    assert!(error.to_string().contains("invalid <min>"), "{}", error);
    assert_eq!(state.view_state(), before);
    Ok(())
}

#[test]
fn data_generation_changes_only_on_a_new_dataset() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let opened = state.data_generation();
    assert_eq!(opened, 1);

    state.execute("range 0 1")?;
    state.execute("zoom 2")?;
    state.execute("vline 1")?;
    assert_eq!(state.data_generation(), opened);

    state.execute(&open_command(&fixture("timestamp.csv")))?;
    assert_eq!(state.data_generation(), opened + 1);
    Ok(())
}

#[test]
fn viewport_revision_tracks_desired_viewport_only() -> TestResult {
    let mut state = CoreState::new();
    assert_eq!(state.viewport_revision(), 0);

    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    assert_eq!(state.viewport_revision(), 1);

    state.execute("vline 1")?;
    state.execute("status")?;
    assert_eq!(state.viewport_revision(), 1);

    state.execute("range 0 1")?;
    assert_eq!(state.viewport_revision(), 2);
    state.execute("zoom 2")?;
    assert_eq!(state.viewport_revision(), 3);
    state.execute("pan 1")?;
    assert_eq!(state.viewport_revision(), 4);
    state.execute("fit")?;
    assert_eq!(state.viewport_revision(), 5);

    let generation = state.generation();
    let live = Viewport {
        x_min: 11.0,
        x_max: 22.0,
        y_min: -1.0,
        y_max: 1.0,
    };
    state.record_engine_viewport(live);
    assert_eq!(state.viewport(), live);
    assert_eq!(state.viewport_revision(), 5);
    assert_eq!(state.generation(), generation);
    Ok(())
}

#[test]
fn categorical_viewport_covers_the_last_slot() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!(
        "{} x=name y=value",
        open_command(&fixture("categories.csv"))
    ))?;
    assert_eq!(
        state.data_range(),
        Some(Viewport {
            x_min: 0.0,
            x_max: 2.0,
            y_min: 10.0,
            y_max: 20.0,
        })
    );
    // The last category center is 1.5; the view must reach past it.
    assert!(state.viewport().x_min < 0.0);
    assert!(state.viewport().x_max > 1.5);
    Ok(())
}
