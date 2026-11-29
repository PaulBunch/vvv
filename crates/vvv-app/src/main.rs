// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Single binary entry point for `vvv`: headless CLI and GUI launcher.

use std::env;
use std::io::{self, Write};
use std::process::ExitCode;
use vvv_core::CoreState;

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Help,
    Version,
    Headless { command: Option<String> },
    Gui,
}

fn parse_args<I>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let _program = iter.next();

    let mut headless = false;
    let mut command: Option<String> = None;

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "-V" | "--version" => return Ok(CliAction::Version),
            "--headless" => headless = true,
            "-c" | "--command" => {
                let value = iter
                    .next()
                    .ok_or_else(|| format!("missing value for {arg}"))?;
                command = Some(value);
                headless = true;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    if headless {
        Ok(CliAction::Headless { command })
    } else {
        Ok(CliAction::Gui)
    }
}

fn usage() -> &'static str {
    "vvv — local-first 2D numerical dataset visualizer\n\n\
     USAGE:\n    \
         vvv [OPTIONS]\n\n\
     OPTIONS:\n    \
         -h, --help             Print help information\n    \
         -V, --version          Print version information\n        \
         --headless             Run in headless CLI mode without launching GUI\n    \
         -c, --command <CMD>    Execute a core command in headless mode\n"
}

fn run<I>(args: I, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode
where
    I: IntoIterator<Item = String>,
{
    let action = match parse_args(args) {
        Ok(action) => action,
        Err(msg) => {
            let _ = writeln!(err, "error: {msg}");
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
        CliAction::Headless { command } => {
            let core = CoreState::new();
            let cmd = command.as_deref().unwrap_or("status");
            match core.execute(cmd) {
                Ok(result) => {
                    let _ = writeln!(out, "{result}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    let _ = writeln!(err, "error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        CliAction::Gui => {
            let core = CoreState::new();
            if let Err(e) = vvv_ui::launch_gui(&core) {
                let _ = writeln!(err, "error: {e}");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
    }
}

fn main() -> ExitCode {
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    run(env::args(), &mut stdout, &mut stderr)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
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
    fn parses_headless_and_command() {
        assert_eq!(
            parse_args(args(&["vvv", "--headless"])),
            Ok(CliAction::Headless { command: None })
        );
        assert_eq!(
            parse_args(args(&["vvv", "-c", "status"])),
            Ok(CliAction::Headless {
                command: Some("status".to_string()),
            })
        );
    }

    #[test]
    fn headless_status_runs_cleanly() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run(args(&["vvv", "--headless"]), &mut out, &mut err);
        assert_eq!(code, ExitCode::SUCCESS);
        let stdout = String::from_utf8_lossy(&out);
        assert!(stdout.contains("vvv-core"));
        assert!(err.is_empty());
    }

    #[test]
    fn unknown_argument_fails() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run(args(&["vvv", "--bogus"]), &mut out, &mut err);
        assert_eq!(code, ExitCode::FAILURE);
        assert!(out.is_empty());
        assert!(!err.is_empty());
    }
}
