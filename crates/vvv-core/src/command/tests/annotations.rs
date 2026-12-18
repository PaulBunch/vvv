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
    let error = state
        .execute("clear-annotations")
        .expect_err("needs confirm");
    assert!(error.is_confirmation_required(), "{error}");
    assert!(error.to_string().contains("confirm=true"), "{error}");
    assert_eq!(state.annotations().len(), 3);
    let output = state.execute("clear-annotations confirm=true")?;
    assert!(output.effects.annotations_dirty);
    assert!(state.annotations().is_empty());
    Ok(())
}

#[test]
fn clear_annotations_rejects_empty_without_asking_for_confirmation() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let error = state
        .execute("clear-annotations")
        .expect_err("no annotations to clear");
    assert!(!error.is_confirmation_required(), "{error}");
    assert!(
        error.to_string().contains("no annotations to clear"),
        "{error}"
    );
    let error = state
        .execute("clear-annotations confirm=true")
        .expect_err("still no annotations");
    assert!(
        error.to_string().contains("no annotations to clear"),
        "{error}"
    );
    Ok(())
}

#[test]
fn clear_annotations_validates_and_applies_confirm_policy() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    let one = state.focus_path().view.ok_or("view")?;
    let two = state.create_view();
    state.execute(&format!("vline 1 view={}", one.get()))?;
    state.execute("hline 2")?;
    let revision = state.annotations_generation();
    let focus = state.focus_snapshot();

    assert!(state.execute("clear-annotations").is_err());
    assert!(state.execute("clear-annotations confirm=false").is_err());
    assert!(state.execute("clear-annotations confirm=maybe").is_err());
    assert!(
        state
            .execute("clear-annotations view=9 confirm=true")
            .is_err()
    );
    assert!(
        state
            .execute("clear-annotations extra confirm=true")
            .is_err()
    );
    assert!(
        state
            .execute("clear-annotations axis=x confirm=true")
            .is_err()
    );
    assert!(
        state
            .execute("clear-annotations confirm=true bogus=1")
            .is_err()
    );
    assert_eq!(state.annotations_generation(), revision);
    assert_eq!(state.view_annotations_for(one).len(), 1);
    assert_eq!(state.view_annotations_for(two).len(), 1);

    state.execute(&format!(
        "clear-annotations view={} confirm=true",
        one.get()
    ))?;
    assert!(state.view_annotations_for(one).is_empty());
    assert_eq!(state.view_annotations_for(two).len(), 1);
    assert_eq!(state.focus_path().view, Some(two));
    assert_eq!(state.focus_snapshot(), focus);
    state.execute("clear-annotations confirm=yes")?;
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
    state.execute("clear-annotations confirm=true")?;
    assert_eq!(state.annotations_generation(), opened + 2);
    Ok(())
}
