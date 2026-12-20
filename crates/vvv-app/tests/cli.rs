// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Headless CLI integration tests: argument mode and stdin batch mode.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn vvv() -> Command {
    Command::new(env!("CARGO_BIN_EXE_vvv"))
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn open_command(path: &Path) -> String {
    format!("open {}", quote(&path.to_string_lossy()))
}

fn quote(value: &str) -> String {
    let mut quoted = String::from("\"");
    for ch in value.chars() {
        if ch == '"' || ch == '\\' {
            quoted.push('\\');
        }
        quoted.push(ch);
    }
    quoted.push('"');
    quoted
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
fn help_states_that_only_bare_vvv_opens_the_gui() -> Result<(), Box<dyn std::error::Error>> {
    let output = vvv().arg("--help").output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("Bare `vvv` opens the GUI"));
    assert!(stdout.contains("headless"));
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn headless_prefix_runs_a_single_command() -> Result<(), Box<dyn std::error::Error>> {
    let path = fixture("series.csv");
    let output = vvv()
        .args(["--headless", "open"])
        .arg(path.as_os_str())
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains(&format!("opened {}", path.display())));
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn file_path_positional_reports_the_gui_hint() -> Result<(), Box<dyn std::error::Error>> {
    let output = vvv().arg("data/series.csv").output()?;
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("looks like a file path"));
    assert!(stderr.contains(":open data/series.csv"));
    assert!(stderr.contains("vvv open data/series.csv"));
    Ok(())
}

#[test]
fn exec_runs_commands_in_order() -> Result<(), Box<dyn std::error::Error>> {
    let path = fixture("series.csv");
    let open = format!("{} x=x y=y", open_command(&path));
    let output = vvv()
        .args(["exec", open.as_str(), "vline 42", "status"])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains(&format!("opened {}", path.display())));
    assert!(stdout.contains("vertical line at 42"));
    assert!(stdout.contains(&format!("dataset: {}", path.display())));
    assert!(stdout.contains("points: 3"));
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn exec_opens_ohlc_dataset_and_reports_bars() -> Result<(), Box<dyn std::error::Error>> {
    let path = fixture("ohlc.csv");
    let open = format!(
        "{} ohlc=open,high,low,close volume=volume",
        open_command(&path)
    );
    let output = vvv().args(["exec", open.as_str(), "status"]).output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains(&format!("opened {}", path.display())));
    assert!(stdout.contains("series: ohlc"));
    assert!(stdout.contains("points: 6"));
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn stdin_batch_skips_comments_and_stops_at_quit() -> Result<(), Box<dyn std::error::Error>> {
    let path = fixture("series.csv");
    let script = format!(
        "# session\n\n{} x=x y=y\nzone 10 20 label=\"Entry zone\"\nquit\nstatus\n",
        open_command(&path)
    );
    let mut child = vvv()
        .arg("--stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or("child stdin unavailable")?;
    stdin.write_all(script.as_bytes())?;
    drop(stdin);

    let output = child.wait_with_output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains(&format!("opened {}", path.display())));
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
    assert!(stderr.contains("run `vvv --help` for CLI usage"));
    assert!(stderr.contains("vvv help` for the command list"));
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
    let path = fixture("my series.csv");
    let output = vvv().arg("open").arg(path.as_os_str()).output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains(&format!("opened {}", path.display())));
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn open_reports_a_missing_file() -> Result<(), Box<dyn std::error::Error>> {
    let path = fixture("missing.csv");
    let output = vvv().arg("open").arg(path.as_os_str()).output()?;
    assert!(!output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stdout.is_empty());
    assert!(stderr.contains("open:"));
    assert!(stderr.contains("cannot read"));
    Ok(())
}

#[test]
fn dataset_only_open_reports_dataset_and_status_lists_datasets()
-> Result<(), Box<dyn std::error::Error>> {
    let path = fixture("series.csv");
    let open = open_command(&path);
    let output = vvv().args(["exec", open.as_str(), "status"]).output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains(&format!(
        "opened {}: dataset 1 added; table view 1 created",
        path.display()
    )));
    assert!(stdout.contains("dataset: <none>"));
    assert!(stdout.contains(&format!("datasets: 1=series {} displayed", path.display())));
    assert!(stdout.contains("focus: view:1"));
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn table_dataset_selector_switches_the_shown_dataset() -> Result<(), Box<dyn std::error::Error>> {
    let series = fixture("series.csv");
    let ohlc = fixture("ohlc.csv");
    let open_series = open_command(&series);
    let open_ohlc = open_command(&ohlc);
    let output = vvv()
        .args([
            "exec",
            open_series.as_str(),
            open_ohlc.as_str(),
            "table dataset=2 hide=time",
            "table dataset=1 hide=y",
        ])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("dataset 2, hidden time"), "{stdout}");
    assert!(stdout.contains("dataset 1, hidden y"), "{stdout}");
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn table_view_lifecycle_and_targeted_command_through_cli() -> Result<(), Box<dyn std::error::Error>>
{
    let series = fixture("series.csv");
    let open_visual = format!("{} x=x y=y", open_command(&series));
    let open_table = open_command(&series);
    let output = vvv()
        .args([
            "exec",
            open_visual.as_str(),
            open_table.as_str(),
            "view-focus 1",
            "table view=2 dataset=1 hide=y search=1 numbers=false",
            "view-list format=list",
            "view-remove view=2 confirm=true",
            "dataset-list",
        ])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(
        stdout.contains("dataset 1, row numbers off, hidden y, search `1`"),
        "{stdout}"
    );
    assert!(
        stdout.contains("id=2 type=table focused=false branch=b1 dataset=1:series series=0"),
        "{stdout}"
    );
    assert!(
        stdout.contains("id=1 type=plot focused=true branch=b1 dataset=1:series series=1"),
        "{stdout}"
    );
    assert!(stdout.contains("removed view 2"), "{stdout}");
    assert!(
        stdout.contains(&format!(
            "id=1 name=series path={} displayed=true",
            series.display()
        )),
        "{stdout}"
    );
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn layout_reports_and_sets_the_global_side() -> Result<(), Box<dyn std::error::Error>> {
    let output = vvv()
        .args([
            "exec",
            "layout",
            "layout split=right",
            "layout split=bottom",
        ])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert_eq!(stdout.matches("layout: right").count(), 2, "{stdout}");
    assert!(stdout.contains("layout: bottom"), "{stdout}");
    assert!(output.stderr.is_empty());

    for line in [
        "layout split=center",
        "layout split=left view=1",
        "layout place=new",
        "layout right",
    ] {
        let output = vvv().args(["exec", line]).output()?;
        assert!(!output.status.success(), "{line} must fail");
        let stderr = String::from_utf8(output.stderr)?;
        assert!(stderr.contains("error:"), "{line}: {stderr}");
    }
    Ok(())
}

#[test]
fn open_defaults_to_place_new_and_focuses_the_new_view() -> Result<(), Box<dyn std::error::Error>> {
    let series = fixture("series.csv");
    let open = format!("{} x=x y=y", open_command(&series));
    let output = vvv()
        .args(["exec", open.as_str(), open.as_str(), "status"])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("focus: view:2"), "{stdout}");
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn view_sync_command_creates_group_and_rejects_value_axes() -> Result<(), Box<dyn std::error::Error>>
{
    let series = fixture("series.csv");
    let open = format!("{} x=x y=y", open_command(&series));
    let output = vvv()
        .args([
            "exec",
            open.as_str(),
            open.as_str(),
            "view-sync view=1,2",
            "status",
        ])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("sync group 1,2 axes=x"), "{stdout}");
    assert!(stdout.contains("sync: 1,2 axes=x"), "{stdout}");
    assert!(output.stderr.is_empty());

    let bad = vvv()
        .args([
            "exec",
            open.as_str(),
            open.as_str(),
            "view-sync view=1,2 axes=left",
        ])
        .output()?;
    assert!(!bad.status.success());
    let stderr = String::from_utf8(bad.stderr)?;
    assert!(stderr.contains("value-axis"), "{stderr}");
    Ok(())
}

#[test]
fn open_place_replace_on_explicit_view_keeps_focus() -> Result<(), Box<dyn std::error::Error>> {
    let series = fixture("series.csv");
    let ohlc = fixture("ohlc.csv");
    let open_series = format!("{} x=x y=y", open_command(&series));
    let open_ohlc = format!(
        "{} ohlc=open,high,low,close volume=volume",
        open_command(&ohlc)
    );
    let replace_one = format!("{} x=x y=y place=replace view=1", open_command(&series));
    let output = vvv()
        .args([
            "exec",
            open_series.as_str(),
            open_ohlc.as_str(),
            replace_one.as_str(),
            "status",
        ])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("focus: view:2"), "{stdout}");
    assert!(
        stdout.contains(&format!("dataset: {}", ohlc.display())),
        "{stdout}"
    );
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn open_placement_errors_are_reported() -> Result<(), Box<dyn std::error::Error>> {
    let series = fixture("series.csv");
    let open = format!("{} x=x y=y", open_command(&series));
    for (extra, needle) in [
        ("split=bottom", "split= requires explicit place=new"),
        (
            "place=new view=1",
            "place=new cannot be combined with view=",
        ),
        ("view=1", "place=replace"),
    ] {
        let bad = format!("{} x=x y=y {extra}", open_command(&series));
        let output = vvv().args(["exec", open.as_str(), bad.as_str()]).output()?;
        assert!(!output.status.success(), "{extra} must fail");
        let stderr = String::from_utf8(output.stderr)?;
        assert!(stderr.contains(needle), "{extra}: {stderr}");
    }
    Ok(())
}

#[test]
fn series_add_uses_registered_dataset_and_rejects_duplicates()
-> Result<(), Box<dyn std::error::Error>> {
    let ohlc = fixture("ohlc.csv");
    let open = format!("{} datetime-column=time y=close", open_command(&ohlc));
    let output = vvv()
        .args([
            "exec",
            open.as_str(),
            "series-add dataset=1 datetime-column=time y=open",
            "status",
        ])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("added open (2) to view 1"), "{stdout}");
    assert!(stdout.contains("series: close, open"), "{stdout}");
    assert!(output.stderr.is_empty());

    let series = fixture("series.csv");
    let open = format!("{} x=x y=y", open_command(&series));
    let output = vvv()
        .args(["exec", open.as_str(), "series-add dataset=1 x=x y=y"])
        .output()?;
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("already on view 1"), "{stderr}");
    Ok(())
}

#[test]
fn volume_pane_size_and_pane_style_commands() -> Result<(), Box<dyn std::error::Error>> {
    let ohlc = fixture("ohlc.csv");
    let open = format!(
        "{} ohlc=open,high,low,close volume=volume",
        open_command(&ohlc)
    );
    let output = vvv()
        .args([
            "exec",
            open.as_str(),
            "series-style volume=pane",
            "view-style overlay-ratio=0.4",
            "view-style pane=2 ratio=0.35",
            "series-style pane=1 series=1 mark=line",
        ])
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("volume pane"), "{stdout}");
    assert!(stdout.contains("overlay-ratio 0.4"), "{stdout}");
    assert!(stdout.contains("view-style pane 2: ratio 0.35"), "{stdout}");
    assert!(output.stderr.is_empty());

    let output = vvv()
        .args(["exec", open.as_str(), "view-style pane=2 grid=false"])
        .output()?;
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("pane 2 is not available"), "{stderr}");

    let output = vvv()
        .args([
            "exec",
            open.as_str(),
            "series-style volume=pane",
            "view-style pane=2 grid=false",
        ])
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("view-style pane 2: grid off"), "{stdout}");

    let output = vvv()
        .args(["exec", open.as_str(), "range 0 1 pane=2"])
        .output()?;
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("pane 2 is not available"), "{stderr}");
    Ok(())
}

#[test]
fn series_list_and_remove_work_through_cli() -> Result<(), Box<dyn std::error::Error>> {
    let ohlc = fixture("ohlc.csv");
    let open = format!("{} datetime-column=time y=open,close", open_command(&ohlc));
    let output = vvv()
        .args([
            "exec",
            open.as_str(),
            "series-list",
            "series-remove series=open",
            "series-list",
        ])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("id=1 name=open dataset=1:ohlc"), "{stdout}");
    assert!(stdout.contains("id=2 name=close"), "{stdout}");
    assert!(stdout.contains("mark=line visible=true"), "{stdout}");
    assert!(stdout.contains("removed open (1) from view 1"), "{stdout}");
    assert_eq!(stdout.matches("name=open").count(), 1, "{stdout}");
    assert_eq!(stdout.matches("name=close").count(), 2, "{stdout}");
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn dataset_list_reports_datasets_and_profile_through_cli() -> Result<(), Box<dyn std::error::Error>>
{
    let series = fixture("series.csv");
    let ohlc = fixture("ohlc.csv");
    let open_series = open_command(&series);
    let open_ohlc = open_command(&ohlc);
    let output = vvv()
        .args([
            "exec",
            open_series.as_str(),
            open_ohlc.as_str(),
            "dataset-list",
        ])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(
        stdout.contains(&format!(
            "id=1 name=series path={} displayed=true",
            series.display()
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "id=2 name=ohlc path={} displayed=true",
            ohlc.display()
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains(
            "profile=inline delimiter=auto header=true trim=true comment=# on-error=abort"
        ),
        "{stdout}"
    );
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn clear_annotations_confirm_policy_through_cli() -> Result<(), Box<dyn std::error::Error>> {
    let series = fixture("series.csv");
    let open = format!("{} x=x y=y", open_command(&series));
    let output = vvv()
        .args(["exec", open.as_str(), "vline 1", "clear-annotations"])
        .output()?;
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("confirm=true"), "{stderr}");
    assert!(stderr.contains("clear-annotations"), "{stderr}");

    let output = vvv()
        .args([
            "exec",
            open.as_str(),
            "vline 1",
            "clear-annotations confirm=true",
            "status",
        ])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("annotations cleared"), "{stdout}");
    assert!(stdout.contains("annotations: 0"), "{stdout}");
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn view_lifecycle_layout_and_list_through_cli() -> Result<(), Box<dyn std::error::Error>> {
    let series = fixture("series.csv");
    let open = format!("{} x=x y=y", open_command(&series));
    let output = vvv()
        .args([
            "exec",
            open.as_str(),
            "view-add split=bottom",
            "layout view=1 ratio=0.4",
            "view-list",
            "view-list format=list",
            "view-focus 2",
            "status",
        ])
        .output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("added empty view 2"), "{stdout}");
    assert!(stdout.contains("layout: view 1 ratio 0.4"), "{stdout}");
    assert!(stdout.contains("b:1 vertical ratio=0.4"), "{stdout}");
    assert!(
        stdout.contains("├── v:1 plot dataset=1:series series=1"),
        "{stdout}"
    );
    assert!(
        stdout.contains("└── v:2 empty dataset=<none> series=0 (focused)"),
        "{stdout}"
    );
    assert!(
        stdout.contains(
            "id=1 type=plot focused=false branch=b1 dataset=1:series series=1 position=1 ratio=0.4"
        ),
        "{stdout}"
    );
    assert!(
        stdout.contains(
            "id=2 type=empty focused=true branch=b1 dataset=<none> series=0 position=2 ratio=0.6"
        ),
        "{stdout}"
    );
    assert!(stdout.contains("focus: view:2"), "{stdout}");
    assert!(output.stderr.is_empty());

    let bad = vvv()
        .args(["exec", open.as_str(), "view-remove view=1"])
        .output()?;
    assert!(!bad.status.success());
    let stderr = String::from_utf8(bad.stderr)?;
    assert!(stderr.contains("view-remove"), "{stderr}");
    assert!(stderr.contains("confirm=true"), "{stderr}");

    let closed = vvv()
        .args([
            "exec",
            open.as_str(),
            "view-add",
            "view-remove view=1 confirm=true",
            "view-list",
        ])
        .output()?;
    assert!(closed.status.success());
    let stdout = String::from_utf8(closed.stdout)?;
    assert!(stdout.contains("removed view 1"), "{stdout}");
    assert!(
        stdout.contains("v:2 empty dataset=<none> series=0 (focused)"),
        "{stdout}"
    );
    assert!(!stdout.contains("v:1 "), "{stdout}");
    assert!(closed.stderr.is_empty());
    Ok(())
}

#[test]
fn removed_commands_are_unknown() -> Result<(), Box<dyn std::error::Error>> {
    for command in ["save", "load-session"] {
        let output = vvv().args(["exec", command]).output()?;
        assert!(!output.status.success(), "{command} must fail");
        let stdout = String::from_utf8(output.stdout)?;
        let stderr = String::from_utf8(output.stderr)?;
        assert!(stdout.is_empty(), "{command}: {stdout}");
        assert!(stderr.contains("unknown command"), "{command}: {stderr}");
    }
    Ok(())
}
