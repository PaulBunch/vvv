// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Command AST, parser, lexical rules, and structured command outcomes.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use crate::layout::{BranchId, LayoutTree};
use crate::profile::ParsingProfile;
use crate::{
    AxisKind, DatasetId, DatasetSummary, Presentation, SeriesId, SyncGroup, ViewId, ViewKind,
    Viewport,
};

use super::catalog::CommandSpec;

/// Error from parsing or executing a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    /// Lexical or grammar error.
    Parse(String),
    /// Unknown command or invalid argument for a known command.
    Execution(String),
    /// A destructive command needs an explicit `confirm=true` opt-in (or GUI dialog).
    ConfirmationRequired(String),
}

impl CommandError {
    fn parse(message: impl Into<String>) -> Self {
        Self::Parse(message.into())
    }

    pub(super) fn execution(message: impl Into<String>) -> Self {
        Self::Execution(message.into())
    }

    pub(super) fn confirmation_required(message: impl Into<String>) -> Self {
        Self::ConfirmationRequired(message.into())
    }

    pub(super) fn with_line(self, line: usize) -> Self {
        match self {
            Self::Parse(message) => Self::Parse(format!("line {line}: {message}")),
            Self::Execution(message) => Self::Execution(format!("line {line}: {message}")),
            Self::ConfirmationRequired(message) => {
                Self::ConfirmationRequired(format!("line {line}: {message}"))
            }
        }
    }

    /// Whether this error was caused by an unknown command name.
    #[must_use]
    pub fn is_unknown_command(&self) -> bool {
        matches!(self, Self::Execution(message) if message.contains("unknown command: "))
    }

    /// Whether the command only waits for the user's confirmation.
    #[must_use]
    pub fn is_confirmation_required(&self) -> bool {
        matches!(self, Self::ConfirmationRequired(_))
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(message)
            | Self::Execution(message)
            | Self::ConfirmationRequired(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for CommandError {}

/// Parsed command AST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Lowercase command name (canonical or alias).
    pub name: String,
    /// Positional arguments in order.
    pub positional: Vec<String>,
    /// `key=value` options with lowercase keys.
    pub options: BTreeMap<String, String>,
}

/// Parses one command line into an AST.
///
/// # Errors
///
/// [`CommandError::Parse`] for an empty line, an unterminated quote, or an
/// empty option name.
pub fn parse(line: &str) -> Result<Command, CommandError> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Err(CommandError::parse("empty command"));
    }

    let tokens = tokenize(trimmed)?;
    let Some((verb, rest)) = tokens.split_first() else {
        return Err(CommandError::parse("empty command"));
    };

    let mut positional = Vec::new();
    let mut options = BTreeMap::new();
    for token in rest {
        if let Some((key, value)) = token.split_once('=') {
            if key.is_empty() {
                return Err(CommandError::parse("empty option name"));
            }
            let key = key.to_ascii_lowercase();
            if options.contains_key(&key) {
                return Err(CommandError::parse(format!("duplicate option key `{key}`")));
            }
            options.insert(key, value.to_string());
        } else {
            positional.push(token.clone());
        }
    }

    Ok(Command {
        name: verb.to_ascii_lowercase(),
        positional,
        options,
    })
}

/// Splits one interactive line into `;`-separated commands.
///
/// Semicolons inside double quotes are literal, matching [`parse`] quoting.
/// Blank segments are dropped.
#[must_use]
pub fn split_sequence(line: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    let mut escaped = false;

    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            ';' if !in_quotes => {
                let part = line[start..index].trim();
                if !part.is_empty() {
                    parts.push(part);
                }
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }

    let tail = line[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn tokenize(line: &str) -> Result<Vec<String>, CommandError> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut chars = line.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                started = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(escaped) => current.push(escaped),
                            None => {
                                return Err(CommandError::parse("unterminated escape in quote"));
                            }
                        },
                        Some(quoted) => current.push(quoted),
                        None => return Err(CommandError::parse("unterminated quote")),
                    }
                }
            }
            ch if ch.is_whitespace() => {
                if started {
                    tokens.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            ch => {
                current.push(ch);
                started = true;
            }
        }
    }

    if started {
        tokens.push(current);
    }
    Ok(tokens)
}

/// State-change hints returned by an executed command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Effects {
    /// The viewport changed.
    pub viewport_dirty: bool,
    /// Annotations changed.
    pub annotations_dirty: bool,
    /// The caller should exit (or stop script execution).
    pub quit: bool,
}

/// Structured status report for the `status` command.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusReport {
    /// Active dataset path of the focused view.
    pub dataset: Option<PathBuf>,
    /// Registered datasets with their display state.
    pub datasets: Vec<DatasetSummary>,
    /// Full-key focus coordinates (`<none>` when no view is focused).
    pub focus: String,
    /// Dataset of the focused or first table view, if any.
    pub table_dataset: Option<DatasetId>,
    /// Number of points loaded.
    pub points: usize,
    /// Loaded series names in mapping order.
    pub series: Vec<String>,
    /// Axis kind of the loaded dataset, if any.
    pub axis: Option<AxisKind>,
    /// Current logical viewport.
    pub viewport: Viewport,
    /// Per-axis modes and ranges for X, left and right.
    pub view: crate::ViewState,
    /// Exact domain bounds of the loaded series, if any.
    pub data_range: Option<Viewport>,
    /// Number of user annotations.
    pub annotations: usize,
    /// Active explicit sync groups.
    pub sync_groups: Vec<SyncGroup>,
}

/// Structured help payload for the `help` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpReport {
    /// Requested command name or alias, if any.
    pub query: Option<String>,
    /// Matching catalog entries (the whole catalog without a query).
    pub commands: Vec<&'static CommandSpec>,
}

/// One session dataset in the `dataset-list` payload.
#[derive(Debug, Clone, PartialEq)]
pub struct DatasetListEntry {
    /// Session-scoped dataset number.
    pub id: DatasetId,
    /// Display name.
    pub name: String,
    /// Source file path.
    pub path: PathBuf,
    /// Whether the dataset feeds the focused view or any table view.
    pub displayed: bool,
    /// Parsing recipe recorded for this dataset.
    pub profile: ParsingProfile,
}

/// Structured result of `dataset-list`.
#[derive(Debug, Clone, PartialEq)]
pub struct DatasetListReport {
    /// Registered session datasets in creation order.
    pub datasets: Vec<DatasetListEntry>,
}

/// One series in the `series-list` payload.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesListEntry {
    /// View-scoped `Series id`.
    pub id: SeriesId,
    /// Display name of the series on the view.
    pub name: String,
    /// Source dataset id.
    pub dataset: DatasetId,
    /// Source dataset display name.
    pub dataset_name: String,
    /// Index of the series in the source dataset.
    pub dataset_series: usize,
    /// How the series is drawn, including `mark` and `visible`.
    pub presentation: Presentation,
}

/// Structured result of `series-list`.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesListReport {
    /// Target view whose series are listed.
    pub view: ViewId,
    /// Series on the view in mapping order, including hidden series.
    pub series: Vec<SeriesListEntry>,
}

/// One view in the `view-list` payload.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewListEntry {
    /// Stable session-scoped `View id`.
    pub id: ViewId,
    /// View type (`plot`, `chart` or `table`).
    pub kind: ViewKind,
    /// Whether this view is the focused view.
    pub focused: bool,
    /// Immediate parent split branch id; `None` for a root leaf.
    pub branch: Option<BranchId>,
    /// Dataset feeding the view's series or table preview, if any.
    pub dataset: Option<DatasetId>,
    /// Display name of the source dataset, if any.
    pub dataset_name: Option<String>,
    /// Number of view series (always 0 for table views).
    pub series: usize,
    /// 1-based position in layout leaf order.
    pub position: usize,
    /// Share of the view inside its parent split, if it has one.
    pub ratio: Option<f32>,
}

/// Structured result of `view-list`.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewListReport {
    /// Views in layout order.
    pub views: Vec<ViewListEntry>,
    /// Root split branch id; `None` for empty or single-leaf layouts.
    pub root_branch: Option<BranchId>,
    /// Full layout tree with branch ids; `None` when there are no views.
    pub layout: Option<LayoutTree>,
}

/// Optional structured payload accompanying a command message.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Payload {
    /// Result of `status`.
    Status(StatusReport),
    /// Result of `help`.
    Help(HelpReport),
    /// Result of `dataset-list`.
    DatasetList(DatasetListReport),
    /// Result of `series-list`.
    SeriesList(SeriesListReport),
    /// Result of `view-list`.
    ViewList(ViewListReport),
}

/// Result of one executed command.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandOutput {
    /// Human-readable status line.
    pub message: String,
    /// Optional structured data for UI and CLI consumers.
    pub payload: Option<Payload>,
    /// State-change hints.
    pub effects: Effects,
}

impl CommandOutput {
    pub(super) fn new(message: String) -> Self {
        Self {
            message,
            payload: None,
            effects: Effects::default(),
        }
    }

    pub(super) fn with_effects(message: String, effects: Effects) -> Self {
        Self {
            message,
            payload: None,
            effects,
        }
    }
}
