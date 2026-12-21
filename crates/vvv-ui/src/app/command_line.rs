// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Interactive command-line execution: sequence handling, confirmation and
//! overlay results.

use vvv_core::CommandOutput;
use vvv_core::CoreState;
use vvv_core::command::{Payload, find, parse, split_sequence};

/// Result of one interactive command line.
pub(super) struct LineOutcome {
    pub(super) quit: bool,
    /// Full multiline result or list payload to show in the temporary overlay.
    pub(super) overlay: Option<String>,
    /// Command part that waits for confirmation.
    pub(super) confirm: Option<String>,
}

fn opens_result_overlay(output: &CommandOutput) -> bool {
    output.message.contains('\n')
        || matches!(
            output.payload,
            Some(
                Payload::Help(_)
                    | Payload::DatasetList(_)
                    | Payload::SeriesList(_)
                    | Payload::ViewList(_)
            )
        )
}

fn canonical_command_line(part: &str) -> String {
    let trimmed = part.trim();
    let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let rest = &trimmed[end..];
    match parse(trimmed) {
        Ok(command) => match find(&command.name) {
            Some(spec) => format!("{}{rest}", spec.name),
            None => trimmed.to_string(),
        },
        Err(_) => trimmed.to_string(),
    }
}

/// Applies one command line and reports overlay/confirm needs.
///
/// `;`-separated commands run in order; an error is reported but does not stop
/// the rest of the line, while `quit` does.
pub(super) fn apply_line_collect(
    core: &mut CoreState,
    status: &mut String,
    line: &str,
) -> LineOutcome {
    let mut messages = Vec::new();
    let mut quit = false;
    let mut overlay = None;
    let mut confirm = None;
    let mut skipped_help = false;
    for part in split_sequence(line) {
        if let Ok(parsed) = parse(part)
            && let Some(spec) = find(&parsed.name)
            && let Some(reason) = spec.unavailable_reason_for(core, &parsed)
        {
            messages.push(format!("{}: {reason}", spec.name));
            continue;
        }
        match core.execute(part) {
            Ok(output) => {
                quit |= output.effects.quit;
                let is_help = matches!(output.payload, Some(Payload::Help(_)));
                if opens_result_overlay(&output) {
                    overlay = Some(output.message.clone());
                }
                if is_help {
                    // The full help is shown in the overlay; echoing its first
                    // line in the status bar would duplicate it.
                    skipped_help = true;
                } else {
                    messages.push(output.message);
                }
                if quit {
                    break;
                }
            }
            Err(error) => {
                if error.is_confirmation_required() {
                    if confirm.is_none() {
                        confirm = Some(canonical_command_line(part));
                    }
                } else {
                    messages.push(format!("error: {error}"));
                }
            }
        }
    }
    if !messages.is_empty() {
        *status = messages.join("; ");
    } else if skipped_help {
        status.clear();
    }
    LineOutcome {
        quit,
        overlay,
        confirm,
    }
}

/// Applies one command line and returns whether the application should quit.
#[cfg(test)]
pub(super) fn apply_line(core: &mut CoreState, status: &mut String, line: &str) -> bool {
    apply_line_collect(core, status, line).quit
}
