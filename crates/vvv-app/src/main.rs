// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Single binary entry point for `vvv`: headless CLI and GUI launcher.

use std::env;
use std::io::{self, Read, Write};
use std::process::ExitCode;
use vvv_core::CoreState;

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Help,
    Version,
    Gui,
    Execute(Vec<String>),
    Stdin,
}

fn parse_args<I>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let _program = iter.next();
    let mut rest: Vec<String> = iter.collect();

    // `--headless` may prefix any command form; the command forms are always
    // headless anyway, so the flag only makes that explicit.
    if rest.first().is_some_and(|arg| arg == "--headless") {
        rest.remove(0);
        if rest.is_empty() {
            return Ok(CliAction::Execute(Vec::new()));
        }
    } else if rest.is_empty() {
        return Ok(CliAction::Gui);
    }

    let first = rest.first().cloned().unwrap_or_default();
    match first.as_str() {
        "-h" | "--help" => Ok(CliAction::Help),
        "-V" | "--version" => Ok(CliAction::Version),
        "--stdin" => {
            if rest.len() > 1 {
                return Err(format!("unexpected argument after --stdin: {}", rest[1]));
            }
            Ok(CliAction::Stdin)
        }
        "-c" | "--command" => {
            let value = rest
                .get(1)
                .cloned()
                .ok_or_else(|| format!("missing value for {first}"))?;
            if rest.len() > 2 {
                return Err(format!("unexpected argument after {first}: {}", rest[2]));
            }
            Ok(CliAction::Execute(vec![value]))
        }
        "exec" => {
            rest.remove(0);
            if rest.is_empty() {
                return Err("exec expects at least one command".to_string());
            }
            Ok(CliAction::Execute(rest))
        }
        option if option.starts_with('-') => Err(format!("unknown argument: {option}")),
        _ => {
            if vvv_core::command::find(&first).is_none() && looks_like_path(&first) {
                return Err(format!(
                    "`{first}` looks like a file path, not a command\n\
                     hint: run `vvv` and open it with `:open {first}`, or run `vvv open {first}`"
                ));
            }
            let line = rest
                .iter()
                .map(|arg| quote_arg(arg))
                .collect::<Vec<_>>()
                .join(" ");
            Ok(CliAction::Execute(vec![line]))
        }
    }
}

/// Heuristic: a first positional that names a file rather than a command.
fn looks_like_path(arg: &str) -> bool {
    arg.contains('/')
        || arg.contains('\\')
        || std::path::Path::new(arg)
            .extension()
            .is_some_and(|ext| !ext.is_empty())
}

/// Re-quotes one already-split CLI argument so the core parser sees the same
/// token boundaries the shell produced.
fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(char::is_whitespace) && !arg.contains('"') {
        return arg.to_string();
    }
    let mut quoted = String::with_capacity(arg.len() + 2);
    quoted.push('"');
    for ch in arg.chars() {
        if ch == '"' || ch == '\\' {
            quoted.push('\\');
        }
        quoted.push(ch);
    }
    quoted.push('"');
    quoted
}

fn usage() -> &'static str {
    "vvv — local-first 2D numerical dataset visualizer\n\n\
     Bare `vvv` opens the GUI. Every other invocation is headless:\n\
     it runs commands, prints the results to stdout, and exits without opening a window.\n\n\
     USAGE:\n    \
         vvv                          Open the GUI\n    \
         vvv <command> [args...]      Run one command headlessly, then exit\n    \
         vvv exec <command> ...       Run several commands headlessly\n    \
         vvv --stdin                  Run a command script from stdin headlessly\n\n\
     OPTIONS:\n    \
         -h, --help             Print help information\n    \
         -V, --version          Print version information\n    \
         --headless             Accepted for clarity; commands are always headless\n    \
         -c, --command <CMD>    Execute one command line headlessly\n    \
         --stdin                Read commands from stdin (blank lines and # comments ignored)\n\n\
     COMMAND HELP:\n    \
         vvv help [command]     List DSL commands or show one command in detail\n\n\
     To open a dataset in the GUI run `vvv` and use `:open <path>`.\n\
     A `--stdin` file is a command script, not a saved session.\n\n\
     EXAMPLES (headless unless bare `vvv`):\n    \
         vvv\n    \
         vvv open data/btcusd.csv\n    \
         vvv exec \"open data/btcusd.csv\" \"range 100 500\" \"status\"\n    \
         vvv --stdin < script.vvv\n"
}

fn run_commands(
    core: &mut CoreState,
    commands: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitCode {
    let script = if commands.is_empty() {
        "status".to_string()
    } else {
        commands.join("\n")
    };
    match core.execute_script(&script) {
        Ok(outputs) => {
            for output in outputs {
                let _ = writeln!(out, "{}", output.message);
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            let _ = writeln!(err, "error: {error}");
            if error.is_unknown_command() {
                let _ = writeln!(
                    err,
                    "hint: run `vvv --help` for CLI usage, or `vvv help` for the command list"
                );
            }
            ExitCode::FAILURE
        }
    }
}

fn run<I, R>(args: I, input: &mut R, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode
where
    I: IntoIterator<Item = String>,
    R: Read,
{
    let action = match parse_args(args) {
        Ok(action) => action,
        Err(message) => {
            let _ = writeln!(err, "error: {message}");
            let _ = write!(err, "{}", usage());
            return ExitCode::FAILURE;
        }
    };

    match action {
        CliAction::Help => {
            let _ = write!(out, "{}", usage());
            ExitCode::SUCCESS
        }
        CliAction::Version => {
            let _ = writeln!(out, "vvv {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        CliAction::Execute(commands) => {
            let mut core = CoreState::new();
            run_commands(&mut core, &commands, out, err)
        }
        CliAction::Stdin => {
            let mut script = String::new();
            if let Err(error) = input.read_to_string(&mut script) {
                let _ = writeln!(err, "error: cannot read stdin: {error}");
                return ExitCode::FAILURE;
            }
            let mut core = CoreState::new();
            run_commands(&mut core, &[script], out, err)
        }
        CliAction::Gui => {
            let core = CoreState::new();
            if let Err(error) = vvv_ui::launch_gui(core) {
                let _ = writeln!(err, "error: {error}");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
    }
}

fn main() -> ExitCode {
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    let mut stdin = io::stdin().lock();
    run(env::args(), &mut stdin, &mut stdout, &mut stderr)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn fixture(name: &str) -> String {
        format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    fn run_with(items: &[&str], input: &mut &[u8]) -> (ExitCode, String, String) {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run(args(items), input, &mut out, &mut err);
        (
            code,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    }

    #[test]
    fn parses_help_and_version() {
        assert_eq!(parse_args(args(&["vvv", "--help"])), Ok(CliAction::Help));
        assert_eq!(
            parse_args(args(&["vvv", "--version"])),
            Ok(CliAction::Version)
        );
    }

    #[test]
    fn bare_invocation_selects_gui() {
        assert_eq!(parse_args(args(&["vvv"])), Ok(CliAction::Gui));
        assert_eq!(
            parse_args(args(&["vvv", "--headless"])),
            Ok(CliAction::Execute(Vec::new()))
        );
    }

    #[test]
    fn headless_prefixes_every_command_form() {
        assert_eq!(
            parse_args(args(&["vvv", "--headless", "open", "data.csv"])),
            Ok(CliAction::Execute(vec!["open data.csv".to_string()]))
        );
        assert_eq!(
            parse_args(args(&[
                "vvv",
                "--headless",
                "exec",
                "open data.csv",
                "status"
            ])),
            Ok(CliAction::Execute(vec![
                "open data.csv".to_string(),
                "status".to_string()
            ]))
        );
        assert_eq!(
            parse_args(args(&["vvv", "--headless", "-c", "status"])),
            Ok(CliAction::Execute(vec!["status".to_string()]))
        );
        assert_eq!(
            parse_args(args(&["vvv", "--headless", "--stdin"])),
            Ok(CliAction::Stdin)
        );
    }

    #[test]
    fn help_states_bare_vvv_is_the_gui() {
        let (code, stdout, stderr) = run_with(&["vvv", "--help"], &mut &b""[..]);
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(stdout.contains("Bare `vvv` opens the GUI"));
        assert!(stdout.contains("headless"));
        assert!(stderr.is_empty());
    }

    #[test]
    fn file_path_positional_suggests_gui_open() {
        let error = parse_args(args(&["vvv", "data.csv"])).unwrap_err();
        assert!(error.contains("looks like a file path"));
        assert!(error.contains(":open data.csv"));
        assert!(error.contains("vvv open data.csv"));

        // A known command that takes a path stays a normal command.
        assert_eq!(
            parse_args(args(&["vvv", "open", "data.csv"])),
            Ok(CliAction::Execute(vec!["open data.csv".to_string()]))
        );
        assert!(parse_args(args(&["vvv", "load-session", "sessions/a.vvv"])).is_ok());
    }

    #[test]
    fn parses_exec_bare_and_stdin() {
        assert_eq!(
            parse_args(args(&["vvv", "exec", "status", "help zoom"])),
            Ok(CliAction::Execute(vec![
                "status".to_string(),
                "help zoom".to_string()
            ]))
        );
        assert_eq!(
            parse_args(args(&["vvv", "open", "data.csv"])),
            Ok(CliAction::Execute(vec!["open data.csv".to_string()]))
        );
        assert_eq!(parse_args(args(&["vvv", "--stdin"])), Ok(CliAction::Stdin));
        assert_eq!(
            parse_args(args(&["vvv", "--headless"])),
            Ok(CliAction::Execute(Vec::new()))
        );
    }

    #[test]
    fn rejects_unknown_and_missing_arguments() {
        assert!(parse_args(args(&["vvv", "--bogus"])).is_err());
        assert!(parse_args(args(&["vvv", "-c"])).is_err());
        assert!(parse_args(args(&["vvv", "exec"])).is_err());
        assert!(parse_args(args(&["vvv", "--stdin", "extra"])).is_err());
    }

    #[test]
    fn bare_command_preserves_arguments_with_spaces() {
        let path = fixture("my series.csv");
        let (code, stdout, stderr) = run_with(&["vvv", "open", path.as_str()], &mut &b""[..]);
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(stdout.contains(&format!("opened {path}")));
        assert!(stderr.is_empty());
    }

    #[test]
    fn quote_arg_keeps_parser_tokens_in_tact() {
        assert_eq!(quote_arg("plain"), "plain");
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(quote_arg("label=Entry zone"), "\"label=Entry zone\"");
        assert_eq!(quote_arg("say \"hi\""), "\"say \\\"hi\\\"\"");
    }

    #[test]
    fn headless_status_runs_cleanly() {
        let (code, stdout, stderr) = run_with(&["vvv", "--headless"], &mut &b""[..]);
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(stdout.contains("dataset:"));
        assert!(stderr.is_empty());
    }

    #[test]
    fn exec_runs_commands_in_order() {
        let path = fixture("series.csv");
        let open = format!("open {}", quote_arg(&path));
        let (code, stdout, stderr) =
            run_with(&["vvv", "exec", open.as_str(), "status"], &mut &b""[..]);
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(stdout.contains(&format!("opened {path}")));
        assert!(stdout.contains(&format!("dataset: {path}")));
        assert!(stdout.contains("points: 3"));
        assert!(stderr.is_empty());
    }

    #[test]
    fn open_reports_missing_file() {
        let path = fixture("missing.csv");
        let (code, stdout, stderr) = run_with(&["vvv", "open", path.as_str()], &mut &b""[..]);
        assert_eq!(code, ExitCode::FAILURE);
        assert!(stdout.is_empty());
        assert!(stderr.contains("open:"));
        assert!(stderr.contains("cannot read"));
    }

    #[test]
    fn stdin_script_skips_comments_and_quits() {
        let path = fixture("series.csv");
        let script = format!(
            "# session\nopen {}\nvline 42 label=\"Breakout\"\nquit\nstatus\n",
            quote_arg(&path)
        );
        let mut input = script.as_bytes();
        let (code, stdout, stderr) = run_with(&["vvv", "--stdin"], &mut input);
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(stdout.contains(&format!("opened {path}")));
        assert!(stdout.contains("vertical line at 42"));
        assert!(!stdout.contains("dataset:"));
        assert!(stderr.is_empty());
    }

    #[test]
    fn command_failure_goes_to_stderr() {
        let (code, stdout, stderr) = run_with(&["vvv", "exec", "bogus"], &mut &b""[..]);
        assert_eq!(code, ExitCode::FAILURE);
        assert!(stdout.is_empty());
        assert!(stderr.contains("unknown command: bogus"));
        assert!(stderr.contains("run `vvv --help` for CLI usage"));
        assert!(stderr.contains("vvv help` for the command list"));
    }
}
