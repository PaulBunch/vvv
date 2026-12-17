// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Lexing, parsing, command sequences, and command resolution tests.

use super::support::*;
use crate::command::split_sequence;
use crate::*;

#[test]
fn parses_quoted_arguments_and_options() -> TestResult {
    let command = parse("vline 1700000000 label=\"Entry zone\"")?;
    assert_eq!(command.name, "vline");
    assert_eq!(command.positional, ["1700000000"]);
    assert_eq!(
        command.options.get("label").map(String::as_str),
        Some("Entry zone")
    );
    Ok(())
}

#[test]
fn parses_quoted_token_inside_argument() -> TestResult {
    let command = parse("open \"data/my series.csv\"")?;
    assert_eq!(command.positional, ["data/my series.csv"]);
    Ok(())
}

#[test]
fn rejects_unterminated_quote() {
    assert!(matches!(
        parse("open \"data.csv"),
        Err(CommandError::Parse(_))
    ));
}

#[test]
fn sequence_splits_outside_quotes() {
    assert_eq!(split_sequence("vline 1; vline 2"), ["vline 1", "vline 2"]);
    assert_eq!(
        split_sequence("vline 1 label=\"a;b\";"),
        ["vline 1 label=\"a;b\""]
    );
    assert!(split_sequence("  ;  ").is_empty());
}

#[test]
fn sequence_continues_after_errors_and_stops_at_quit() {
    let mut state = CoreState::new();
    state.create_view();
    let results = state.execute_sequence("vline 1; bogus; vline 2");
    assert_eq!(results.len(), 3);
    assert!(results.first().is_some_and(Result::is_ok));
    assert!(results.get(1).is_some_and(Result::is_err));
    assert!(results.get(2).is_some_and(Result::is_ok));
    assert_eq!(state.annotations().len(), 2);

    let results = state.execute_sequence("vline 3; quit; vline 4");
    assert_eq!(results.len(), 2);
    assert!(
        results
            .get(1)
            .is_some_and(|result| result.as_ref().is_ok_and(|output| output.effects.quit))
    );
    assert_eq!(state.annotations().len(), 3);
}

#[test]
fn command_names_and_option_keys_are_case_insensitive() -> TestResult {
    let mut state = CoreState::new();
    let path = fixture("simple.csv");
    state.execute(&format!("{} x=x y=y", open_command(&path)))?;
    state.execute("VL 10 LABEL=\"Breakout\"")?;
    assert_eq!(state.dataset_path(), Some(path.as_path()));
    assert_eq!(
        state.annotations(),
        [Annotation::VerticalLine {
            x: Anchor::Continuous(10.0),
            label: Some("Breakout".to_string()),
        }]
    );
    Ok(())
}

#[test]
fn aliases_resolve() -> TestResult {
    let mut state = CoreState::new();
    state.execute(&format!("{} x=x y=y", open_command(&fixture("simple.csv"))))?;
    state.execute("r 0 100")?;
    state.execute("z 2")?;
    state.execute("p 1 -1")?;
    state.execute("vl 5")?;
    state.execute("hl 6")?;
    state.execute("zn 1 2")?;
    state.execute("info")?;
    state.execute("ca")?;
    assert!(state.annotations().is_empty());
    Ok(())
}

#[test]
fn script_skips_comments_and_stops_at_quit() -> TestResult {
    let mut state = CoreState::new();
    let script = format!(
        "# header\n\n{} x=x y=y\nvline 42 label=\"Breakout\"\nquit\nstatus\n",
        open_command(&fixture("simple.csv"))
    );
    let outputs = state.execute_script(&script)?;
    assert_eq!(outputs.len(), 3);
    let last = outputs.last().ok_or("missing output")?;
    assert!(last.effects.quit);
    assert_eq!(state.annotations().len(), 1);
    Ok(())
}

#[test]
fn invalid_arguments_are_reported() {
    let mut state = CoreState::new();
    state.create_view();
    assert!(matches!(
        state.execute("range 10 10"),
        Err(CommandError::Execution(_))
    ));
    assert!(matches!(
        state.execute("zoom 0"),
        Err(CommandError::Execution(_))
    ));
    assert!(matches!(
        state.execute("zone 5 1"),
        Err(CommandError::Execution(_))
    ));
    assert!(matches!(
        state.execute("vline abc"),
        Err(CommandError::Execution(_))
    ));
    assert!(matches!(
        state.execute("pan"),
        Err(CommandError::Execution(_))
    ));
    for removed in ["save", "load-session a.vvv", "range-mode axis=x mode=auto"] {
        assert!(
            state
                .execute(removed)
                .is_err_and(|error| error.to_string().contains("unknown command")),
            "{removed} must be an unknown command"
        );
    }
    assert!(
        state
            .execute("range 0 1 mode=auto")
            .is_err_and(|error| error.to_string().contains("unknown option `mode`"))
    );
}

#[test]
fn duplicate_option_key_is_a_parse_error() {
    assert!(matches!(
        parse("range 0 1 axis=x axis=left"),
        Err(CommandError::Parse(message)) if message.contains("duplicate option key")
    ));
}

#[test]
fn unknown_command_is_reported() {
    let mut state = CoreState::new();
    assert!(matches!(
        state.execute("bogus"),
        Err(CommandError::Execution(_))
    ));
}

#[test]
fn script_error_reports_line_number() {
    let mut state = CoreState::new();
    let script = format!(
        "# c\n{} x=x y=y\nbogus\n",
        open_command(&fixture("simple.csv"))
    );
    let error = state.execute_script(&script);
    assert!(
        matches!(error, Err(CommandError::Execution(message)) if message.starts_with("line 3:"))
    );
}

#[test]
fn find_matches_aliases_case_insensitively() {
    assert_eq!(find("INFO").map(|spec| spec.name), Some("status"));
    assert_eq!(find("?").map(|spec| spec.name), Some("help"));
    assert!(find("missing").is_none());
    for absent in [
        "save",
        "load-session",
        "range-mode",
        "views",
        "layout",
        "series-add",
    ] {
        assert!(find(absent).is_none(), "`{absent}` must not exist");
    }
}
