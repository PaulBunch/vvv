// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Headless CLI integration tests: argument mode and stdin batch mode.

use std::io::Write;
use std::process::{Command, Stdio};

fn vvv() -> Command {
    Command::new(env!("CARGO_BIN_EXE_vvv"))
}

#[test]
fn version_prints_package_version() -> Result<(), Box<dyn std::error::Error>> {
    let output = vvv().arg("--version").output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.starts_with("vvv "));
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn exec_runs_commands_in_order() -> Result<(), Box<dyn std::error::Error>> {
    let output = vvv()
        .args(["exec", "open data.csv", "vline 42", "status"])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("opened data.csv"));
    assert!(stdout.contains("vertical line at 42"));
    assert!(stdout.contains("dataset: data.csv"));
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn stdin_batch_skips_comments_and_stops_at_quit() -> Result<(), Box<dyn std::error::Error>> {
    let mut child = vvv()
        .arg("--stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or("child stdin unavailable")?;
    stdin.write_all(
        b"# session\n\nopen data.csv\nzone 10 20 label=\"Entry zone\"\nquit\nstatus\n",
    )?;
    drop(stdin);

    let output = child.wait_with_output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("opened data.csv"));
    assert!(stdout.contains("zone [10, 20]"));
    assert!(!stdout.contains("dataset:"));
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn failure_returns_nonzero_and_reports_on_stderr() -> Result<(), Box<dyn std::error::Error>> {
    let output = vvv().args(["exec", "bogus"]).output()?;
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("unknown command: bogus"));
    Ok(())
}

#[test]
fn bare_command_is_executed() -> Result<(), Box<dyn std::error::Error>> {
    let output = vvv().args(["status"]).output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("dataset: <none>"));
    Ok(())
}

#[test]
fn bare_command_keeps_path_with_spaces() -> Result<(), Box<dyn std::error::Error>> {
    let output = vvv().args(["open", "data/my series.csv"]).output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("opened data/my series.csv"));
    assert!(output.stderr.is_empty());
    Ok(())
}
