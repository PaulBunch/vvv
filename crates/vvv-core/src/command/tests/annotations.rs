// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Logical annotation tests.

use super::support::*;
use crate::*;

#[test]
fn annotation_axis_selects_the_value_axis() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    state.execute("hline 2")?;
    state.execute("hline 3 axis=left")?;
    state.execute("vline 1 axis=x")?;
    state.execute("zone 4 5 axis=x")?;
    assert_eq!(
        state.annotations(),
        [
            Annotation::HorizontalLine {
                y: 2.0,
                axis: YAxis::Right,
                label: None,
            },
            Annotation::HorizontalLine {
                y: 3.0,
                axis: YAxis::Left,
                label: None,
            },
            Annotation::VerticalLine {
                x: Anchor::Continuous(1.0),
                label: None,
            },
            Annotation::Zone {
                x1: Anchor::Continuous(4.0),
                x2: Anchor::Continuous(5.0),
                label: None,
            },
        ]
    );
    assert!(state.execute("hline 1 axis=x").is_err());
    assert!(state.execute("vline 1 axis=left").is_err());
    assert!(state.execute("zone 1 2 axis=right").is_err());
    assert!(state.execute("hline 1 axis=y").is_err());
    assert!(state.execute("vline 1 axis=bottom").is_ok());
    assert!(state.execute("hline 1 axis=right").is_ok());
    Ok(())
}

#[test]
fn annotations_add_and_clear() -> TestResult {
    let mut state = CoreState::new();
    state.create_view();
    state.execute("vline 1 label=\"a\"")?;
    state.execute("hline 2")?;
    state.execute("zone 3 4 label=\"b\"")?;
    assert_eq!(
        state.annotations(),
        [
            Annotation::VerticalLine {
                x: Anchor::Continuous(1.0),
                label: Some("a".to_string()),
            },
            Annotation::HorizontalLine {
                y: 2.0,
                axis: YAxis::Right,
                label: None,
            },
            Annotation::Zone {
                x1: Anchor::Continuous(3.0),
                x2: Anchor::Continuous(4.0),
                label: Some("b".to_string()),
            },
        ]
    );
    let output = state.execute("clear-annotations")?;
    assert!(output.effects.annotations_dirty);
    assert!(state.annotations().is_empty());
    Ok(())
}

#[test]
fn timestamp_axis_uses_timestamp_anchors() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&open_command(&fixture("timestamp.csv")))?;
    state.execute("vline 1704153600")?;
    state.execute("zone 1704153600 1704240000")?;

    assert_eq!(state.axis_kind(), Some(AxisKind::ContinuousDateTime));
    assert_eq!(state.domain_key(), Some(KeyKind::Timestamp));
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
    assert!(output.message.contains("axis: continuous-datetime"));
    Ok(())
}

#[test]
fn category_axis_anchors_store_the_key() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!(
        "{} x=name y=value",
        open_command(&fixture("categories.csv"))
    ))?;
    state.execute("vline 1")?;
    assert_eq!(
        state.annotations(),
        [Annotation::VerticalLine {
            x: Anchor::Category("A".to_string()),
            label: None,
        }]
    );
    Ok(())
}

#[test]
fn annotations_generation_tracks_annotation_changes() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let opened = state.annotations_generation();

    state.execute("vline 1")?;
    assert_eq!(state.annotations_generation(), opened + 1);
    state.execute("range 0 1")?;
    assert_eq!(state.annotations_generation(), opened + 1);
    state.execute("clear-annotations")?;
    assert_eq!(state.annotations_generation(), opened + 2);
    Ok(())
}
