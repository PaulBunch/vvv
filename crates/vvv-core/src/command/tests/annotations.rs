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
                pane: None,
            },
            Annotation::HorizontalLine {
                y: 3.0,
                axis: YAxis::Left,
                label: None,
                pane: None,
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
                pane: None,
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
fn horizontal_annotations_target_the_focused_pane_by_default() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    let view = state.focus_path().view.ok_or("view")?;
    state.execute("series-style volume=pane")?;

    state.execute("hline 10")?;
    assert_eq!(
        state.annotations().last(),
        Some(&Annotation::HorizontalLine {
            y: 10.0,
            axis: YAxis::Right,
            label: None,
            pane: Some(PRIMARY_PANE),
        })
    );

    state.set_view_active_pane(view, Some(VOLUME_PANE))?;
    state.execute("hline 1000 label=volume")?;
    assert_eq!(
        state.annotations().last(),
        Some(&Annotation::HorizontalLine {
            y: 1000.0,
            axis: YAxis::Right,
            label: Some("volume".to_string()),
            pane: Some(VOLUME_PANE),
        })
    );

    state.execute("hline 20 pane=1 axis=y")?;
    assert_eq!(
        state.annotations().last(),
        Some(&Annotation::HorizontalLine {
            y: 20.0,
            axis: YAxis::Right,
            label: None,
            pane: Some(PRIMARY_PANE),
        })
    );

    // An explicit view uses that view's remembered active pane.
    let other = state.create_view();
    state.execute(&format!("hline 1500 view={}", view.get()))?;
    assert_eq!(
        state.view_annotations_for(view).last(),
        Some(&Annotation::HorizontalLine {
            y: 1500.0,
            axis: YAxis::Right,
            label: None,
            pane: Some(VOLUME_PANE),
        })
    );
    assert!(state.view_annotations_for(other).is_empty());
    assert_eq!(state.focus_path().view, Some(other));
    state.activate_view(view)?;

    for line in [
        "hline 1 pane=0",
        "hline 1 pane=3",
        "hline 1 pane=2 axis=left",
        "vline 1 pane=2",
    ] {
        assert!(state.execute(line).is_err(), "accepted `{line}`");
    }

    let mut plain = open_chart_dataset("annotations-plain", "x,a\n1,10\n2,20\n", "a")?;
    plain.execute("hline 5")?;
    assert_eq!(
        plain.annotations(),
        [Annotation::HorizontalLine {
            y: 5.0,
            axis: YAxis::Right,
            label: None,
            pane: None,
        }]
    );
    assert!(plain.execute("hline 5 pane=1").is_err());
    Ok(())
}

#[test]
fn clear_annotations_can_target_one_pane() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    state.execute("series-style volume=pane")?;
    state.execute("vline 1")?;
    state.execute("hline 10 pane=1")?;
    state.execute("hline 1000 pane=2")?;
    assert_eq!(state.annotations().len(), 3);

    let error = state
        .execute("clear-annotations pane=2")
        .expect_err("needs confirm");
    assert!(error.is_confirmation_required(), "{error}");
    assert_eq!(state.annotations().len(), 3);

    let output = state.execute("clear-annotations pane=2 confirm=true")?;
    assert!(output.message.contains("on pane 2"), "{}", output.message);
    assert_eq!(state.annotations().len(), 2);
    assert!(matches!(
        state.annotations()[0],
        Annotation::VerticalLine { .. }
    ));
    assert!(matches!(
        state.annotations()[1],
        Annotation::HorizontalLine {
            pane: Some(PRIMARY_PANE),
            ..
        }
    ));

    let error = state
        .execute("clear-annotations pane=2 confirm=true")
        .expect_err("nothing left on pane 2");
    assert!(!error.is_confirmation_required(), "{error}");
    assert!(
        error
            .to_string()
            .contains("no annotations to clear on pane 2"),
        "{error}"
    );

    state.execute("clear-annotations pane=1 confirm=true")?;
    assert_eq!(state.annotations().len(), 1);
    assert!(matches!(
        state.annotations()[0],
        Annotation::VerticalLine { .. }
    ));
    assert!(
        state
            .execute("clear-annotations pane=3 confirm=true")
            .is_err()
    );
    Ok(())
}

#[test]
fn removing_an_annotated_pane_requires_confirmation_and_clears_it() -> TestResult {
    let mut state = open_ohlc_fixture()?;
    let view = state.focus_path().view.ok_or("view")?;
    state.execute("series-style volume=pane")?;
    state.execute("vline 1")?;
    state.execute("hline 10 pane=1")?;
    state.execute("hline 1000 pane=2")?;

    let error = state
        .execute("series-style volume=off")
        .expect_err("needs confirm");
    assert!(error.is_confirmation_required(), "{error}");
    assert!(error.to_string().contains("confirm=true"), "{error}");
    assert_eq!(state.view_panes(view), [PRIMARY_PANE, VOLUME_PANE]);
    assert_eq!(state.annotations().len(), 3);

    let error = state
        .execute("series-style volume=off confirm=false")
        .expect_err("confirm must be true");
    assert!(
        error.to_string().contains("confirm must be true"),
        "{error}"
    );
    assert_eq!(state.view_panes(view), [PRIMARY_PANE, VOLUME_PANE]);

    let output = state.execute("series-style volume=off confirm=true")?;
    assert!(
        output.message.contains("cleared 1 pane annotation"),
        "{}",
        output.message
    );
    assert_eq!(state.view_panes(view), [PRIMARY_PANE]);
    assert_eq!(state.annotations().len(), 2);
    assert!(state.annotations().iter().all(|annotation| !matches!(
        annotation,
        Annotation::HorizontalLine {
            pane: Some(VOLUME_PANE),
            ..
        }
    )));

    // Without pane annotations removing the pane needs no confirmation.
    state.execute("series-style volume=pane")?;
    state.execute("series-style volume=off")?;
    assert_eq!(state.view_panes(view), [PRIMARY_PANE]);

    // An unrelated pane removal keeps the remaining annotations.
    state.execute("series-style volume=pane")?;
    state.execute("hline 2000 pane=2")?;
    state.execute("series-style volume=overlay confirm=true")?;
    assert_eq!(state.view_panes(view), [PRIMARY_PANE]);
    assert_eq!(state.annotations().len(), 2);
    Ok(())
}

#[test]
fn horizontal_annotations_default_to_the_only_used_value_axis() -> TestResult {
    let mut state = open_chart_dataset("annotations-left", "x,a\n1,10\n2,20\n", "a")?;
    state.execute("series-style y-axis=left")?;
    state.execute("hline 15")?;
    assert_eq!(
        state.annotations().last(),
        Some(&Annotation::HorizontalLine {
            y: 15.0,
            axis: YAxis::Left,
            label: None,
            pane: None,
        })
    );
    state.execute("hline 16 axis=right")?;
    assert_eq!(
        state.annotations().last(),
        Some(&Annotation::HorizontalLine {
            y: 16.0,
            axis: YAxis::Right,
            label: None,
            pane: None,
        })
    );

    let mut mixed = open_chart_dataset("annotations-mixed", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
    mixed.execute("series-style series=a y-axis=left")?;
    mixed.execute("hline 15")?;
    assert_eq!(
        mixed.annotations().last(),
        Some(&Annotation::HorizontalLine {
            y: 15.0,
            axis: YAxis::Right,
            label: None,
            pane: None,
        })
    );
    Ok(())
}

#[test]
fn horizontal_annotations_follow_a_series_to_the_only_used_axis() -> TestResult {
    let mut state = open_chart_dataset("annotations-axis-follow", "x,a\n1,10\n2,20\n", "a")?;
    state.execute("hline 15")?;
    let output = state.execute("series-style y-axis=left")?;
    assert!(
        output.message.contains("moved 1 annotation to left axis"),
        "{}",
        output.message
    );
    assert_eq!(
        state.annotations(),
        [Annotation::HorizontalLine {
            y: 15.0,
            axis: YAxis::Left,
            label: None,
            pane: None,
        }]
    );

    let output = state.execute("series-style y-axis=right")?;
    assert!(
        output.message.contains("moved 1 annotation to right axis"),
        "{}",
        output.message
    );
    assert_eq!(
        state.annotations(),
        [Annotation::HorizontalLine {
            y: 15.0,
            axis: YAxis::Right,
            label: None,
            pane: None,
        }]
    );

    // Hiding the series is not an axis change: annotations stay put.
    state.execute("series-style visible=false")?;
    assert_eq!(
        state.annotations(),
        [Annotation::HorizontalLine {
            y: 15.0,
            axis: YAxis::Right,
            label: None,
            pane: None,
        }]
    );
    state.execute("series-style visible=true")?;

    // With two axes in use an annotation stays on its own axis.
    let mut two = open_chart_dataset(
        "annotations-axis-mixed",
        "x,a,b\n1,10,100\n2,20,200\n",
        "a,b",
    )?;
    two.execute("hline 15 axis=right")?;
    two.execute("series-style series=a y-axis=left")?;
    assert_eq!(
        two.annotations(),
        [Annotation::HorizontalLine {
            y: 15.0,
            axis: YAxis::Right,
            label: None,
            pane: None,
        }]
    );
    // Once the right axis empties, its annotations move to the remaining one.
    let output = two.execute("series-style series=b y-axis=left")?;
    assert!(
        output.message.contains("moved 1 annotation to left axis"),
        "{}",
        output.message
    );
    assert_eq!(
        two.annotations(),
        [Annotation::HorizontalLine {
            y: 15.0,
            axis: YAxis::Left,
            label: None,
            pane: None,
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
