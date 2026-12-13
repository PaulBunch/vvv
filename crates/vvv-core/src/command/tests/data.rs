// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Data loading, session, and parsing-profile tests.

use super::support::*;
use crate::*;

#[test]
fn open_resets_viewport_and_records_path() -> TestResult {
    let mut state = CoreState::new();
    state.execute("vline 1")?;
    state.execute("range 5 10")?;
    let path = fixture("simple.csv");
    state.execute(&open_command(&path))?;
    assert_eq!(state.series_count(), 1);
    assert_eq!(state.point_count(), 3);
    assert_eq!(state.dataset_path(), Some(path.as_path()));
    let range = Viewport {
        x_min: 0.0,
        x_max: 2.0,
        y_min: 1.0,
        y_max: 5.0,
    };
    assert_eq!(state.data_range(), Some(range));
    let view = state.viewport();
    assert!((view.x_min - -0.06).abs() < 1e-9);
    assert!((view.x_max - 2.06).abs() < 1e-9);
    assert!((view.y_min - 0.88).abs() < 1e-9);
    assert!((view.y_max - 5.12).abs() < 1e-9);
    assert!(state.annotations().is_empty());
    Ok(())
}

#[test]
fn failed_open_keeps_previous_state() -> TestResult {
    let mut state = CoreState::new();
    let path = fixture("simple.csv");
    state.execute(&open_command(&path))?;
    state.execute("vline 1")?;
    let before = state.viewport();

    let missing = fixture("missing.csv");
    assert!(matches!(
        state.execute(&open_command(&missing)),
        Err(CommandError::Execution(_))
    ));
    assert_eq!(state.dataset_path(), Some(path.as_path()));
    assert_eq!(state.point_count(), 3);
    assert_eq!(state.viewport(), before);
    assert_eq!(state.annotations().len(), 1);

    let empty = fixture("empty.csv");
    assert!(matches!(
        state.execute(&open_command(&empty)),
        Err(CommandError::Execution(_))
    ));
    assert_eq!(state.dataset_path(), Some(path.as_path()));
    Ok(())
}

#[test]
fn invalid_csv_is_reported_with_line_number() {
    let mut state = CoreState::new();
    let error = state.execute(&open_command(&fixture("invalid.csv")));
    assert!(matches!(error, Err(CommandError::Execution(message)) if message.contains("line 3")));
    assert!(state.dataset_path().is_none());
}

#[test]
fn save_defaults_to_sidecar_path() -> TestResult {
    let dataset =
        std::env::temp_dir().join(format!("vvv-sidecar-{}-{}.csv", std::process::id(), "save"));
    std::fs::write(&dataset, "0,1\n1,2\n")?;
    let mut state = CoreState::new();
    state.execute(&open_command(&dataset))?;
    state.execute("save")?;

    let expected = dataset.with_extension("session.vvv");
    assert_eq!(state.session_path(), Some(expected.as_path()));
    assert!(expected.exists());

    let explicit =
        std::env::temp_dir().join(format!("vvv-explicit-{}-save.vvv", std::process::id()));
    state.execute(&format!("save {}", quote(&explicit.to_string_lossy())))?;
    assert_eq!(state.session_path(), Some(explicit.as_path()));
    assert!(explicit.exists());

    let _ = std::fs::remove_file(&dataset);
    let _ = std::fs::remove_file(&expected);
    let _ = std::fs::remove_file(&explicit);
    Ok(())
}

#[test]
fn load_session_restores_state() -> TestResult {
    let path = std::env::temp_dir().join(format!("vvv-load-{}-{}.vvv", std::process::id(), "load"));
    std::fs::write(
        &path,
        "vvv-session 1\nviewport 1 9 -2 2\nvline x:4 label=Entry\n",
    )?;

    let mut state = CoreState::new();
    state.execute(&format!("load-session {}", quote(&path.to_string_lossy())))?;
    let _ = std::fs::remove_file(&path);

    assert_eq!(state.session_path(), Some(path.as_path()));
    assert_eq!(
        state.viewport(),
        Viewport {
            x_min: 1.0,
            x_max: 9.0,
            y_min: -2.0,
            y_max: 2.0,
        }
    );
    assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Manual);
    assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);
    assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);
    assert_eq!(
        state.annotations(),
        [Annotation::VerticalLine {
            x: Anchor::Continuous(4.0),
            label: Some("Entry".to_string()),
        }]
    );
    assert!(state.viewport_revision() > 0);
    assert!(state.annotations_generation() > 0);
    Ok(())
}

#[test]
fn open_maps_multiple_y_series_and_lists_them_in_status() -> TestResult {
    let dataset = temp_file("multi", "csv");
    std::fs::write(&dataset, "date,a,b\n1,10,100\n2,20,200\n")?;
    let mut state = CoreState::new();
    state.execute(&format!(
        "open {} x=date y=a,b",
        quote(&dataset.to_string_lossy())
    ))?;

    assert_eq!(state.series_count(), 2);
    assert_eq!(state.point_count(), 4);
    assert_eq!(
        state.data_range(),
        Some(Viewport {
            x_min: 1.0,
            x_max: 2.0,
            y_min: 10.0,
            y_max: 200.0,
        })
    );
    let data = state.data().ok_or("missing dataset")?;
    assert!(!data.name.is_empty());
    assert_eq!(data.series_names().collect::<Vec<_>>(), ["a", "b"]);

    let output = state.execute("status")?;
    assert!(output.message.contains("series: a, b"));
    let Some(Payload::Status(report)) = output.payload else {
        return Err("missing status payload".into());
    };
    assert_eq!(report.series, ["a", "b"]);

    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn open_inline_profile_builds_options() -> TestResult {
    let dataset = temp_file("inline", "csv");
    std::fs::write(&dataset, "! note\n1;2\n3;4\n")?;
    let path = quote(&dataset.to_string_lossy());

    let mut state = CoreState::new();
    state.execute(&format!(
        "open {path} delimiter=; header=false comment=! trim=true"
    ))?;
    assert_eq!(state.point_count(), 2);
    assert_eq!(
        state.data_range(),
        Some(Viewport {
            x_min: 1.0,
            x_max: 3.0,
            y_min: 2.0,
            y_max: 4.0,
        })
    );
    assert!(state.profile.is_some());

    let error = state.execute(&format!("open {path} bogus=1"));
    assert!(
        matches!(error, Err(CommandError::Execution(message)) if message.contains("unknown option `bogus`"))
    );
    let _ = std::fs::remove_file(&dataset);
    Ok(())
}

#[test]
fn profile_save_list_delete_and_reopen_by_name() -> TestResult {
    let dataset = temp_file("profiles", "csv");
    std::fs::write(
        &dataset,
        "date;open;close\n02/01/2024;5;6\n03/01/2024;7;8\n",
    )?;
    let store = temp_file("profiles", "json");
    let _ = std::fs::remove_file(&store);
    let path = quote(&dataset.to_string_lossy());

    let mut state = CoreState::new();
    state.profile_store = Some(store.clone());
    state.execute(&format!(
        "open {path} delimiter=; datetime-column=date datetime-format=%d/%m/%Y x=date y=open"
    ))?;
    let points = state.series().map(|series| series.points().to_vec());
    state.execute("profile-save btc")?;
    assert!(state.execute("profile-list")?.message.contains("btc"));

    let mut reopened = CoreState::new();
    reopened.profile_store = Some(store.clone());
    reopened.execute(&format!("open {path} profile=btc"))?;
    assert_eq!(
        reopened.series().map(|series| series.points().to_vec()),
        points
    );
    assert_eq!(reopened.axis_kind(), Some(AxisKind::ContinuousDateTime));

    reopened.execute("profile-delete btc")?;
    assert_eq!(
        reopened.execute("profile-list")?.message,
        "no saved profiles"
    );

    let _ = std::fs::remove_file(&dataset);
    let _ = std::fs::remove_file(&store);
    Ok(())
}

#[test]
fn open_ohlc_builds_bars() -> TestResult {
    let path = quote(&fixture("ohlc.csv").to_string_lossy());
    let mut state = CoreState::new();
    state.execute(&format!(
        "open {path} ohlc=open,high,low,close volume=volume"
    ))?;

    assert_eq!(state.point_count(), 6);
    assert_eq!(state.axis_kind(), Some(AxisKind::ContinuousDateTime));
    assert_eq!(
        state.data_range(),
        Some(Viewport {
            x_min: 1_704_153_600.0,
            x_max: 1_704_171_600.0,
            y_min: 95.0,
            y_max: 120.0,
        })
    );
    let series = state.series().ok_or("missing series")?;
    assert!(series.is_ohlc());
    let bars = series.bars().ok_or("missing bars")?;
    assert_eq!(bars.len(), 6);
    assert_eq!(bars.volume.as_ref().map(Vec::len), Some(6));

    let output = state.execute("status")?;
    assert!(output.message.contains("series: ohlc"));
    Ok(())
}

#[test]
fn profile_reopen_preserves_ohlc_bars() -> TestResult {
    let dataset = temp_file("ohlc-profile", "csv");
    std::fs::write(
        &dataset,
        "time,open,high,low,close\n2024-01-02T00:00:00Z,100,110,95,105\n2024-01-02T01:00:00Z,105,112,100,108\n",
    )?;
    let store = temp_file("ohlc-profiles", "json");
    let _ = std::fs::remove_file(&store);
    let path = quote(&dataset.to_string_lossy());

    let mut state = CoreState::new();
    state.profile_store = Some(store.clone());
    state.execute(&format!(
        "open {path} datetime-column=time ohlc=open,high,low,close"
    ))?;
    let bars = state.series().and_then(Series::bars).cloned();
    assert!(bars.is_some());
    state.execute("profile-save ohlc")?;

    let mut reopened = CoreState::new();
    reopened.profile_store = Some(store.clone());
    reopened.execute(&format!("open {path} profile=ohlc"))?;
    assert_eq!(reopened.series().and_then(Series::bars).cloned(), bars);
    assert_eq!(reopened.axis_kind(), Some(AxisKind::ContinuousDateTime));

    let _ = std::fs::remove_file(&dataset);
    let _ = std::fs::remove_file(&store);
    Ok(())
}

#[test]
fn open_profile_reports_skipped_rows() -> TestResult {
    let dataset = temp_file("skipped", "csv");
    std::fs::write(&dataset, "x,y\n1,2\n3,oops\n")?;
    let mut state = CoreState::new();
    state.execute(&format!(
        "open {} on-error=ignore x=x y=y",
        quote(&dataset.to_string_lossy())
    ))?;
    assert_eq!(state.point_count(), 1);
    assert_eq!(state.series().map(|series| series.points()[0].y), Some(2.0));
    Ok(())
}

#[test]
fn profile_errors_are_reported() {
    let mut state = CoreState::new();
    state.profile_store = Some(temp_file("errors", "json"));
    assert!(matches!(
        state.execute("profile-save x"),
        Err(CommandError::Execution(message)) if message.contains("no active profile")
    ));

    let path = quote(&fixture("simple.csv").to_string_lossy());
    assert!(matches!(
        state.execute(&format!("open {path} profile=missing")),
        Err(CommandError::Execution(message)) if message.contains("unknown profile")
    ));
    assert!(matches!(
        state.execute(&format!("open {path} profile=x delimiter=,")),
        Err(CommandError::Execution(message)) if message.contains("cannot be combined")
    ));
    assert!(matches!(
        state.execute("profile-delete missing"),
        Err(CommandError::Execution(message)) if message.contains("unknown profile")
    ));
}

#[test]
fn open_rejects_bad_inline_option_values() {
    let path = quote(&fixture("simple.csv").to_string_lossy());
    let mut state = CoreState::new();
    for option in [
        "on-error=concat",
        "zone=Mars/Olympus",
        "epoch=nanos",
        "x-kind=logarithmic",
        "header=maybe",
    ] {
        assert!(
            matches!(
                state.execute(&format!("open {path} {option}")),
                Err(CommandError::Execution(_))
            ),
            "accepted {option}"
        );
    }
}
