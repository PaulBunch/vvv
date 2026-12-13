// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Unified command surface: AST, parser, static catalog, and execution.
//!
//! The same parser and executor serve the terminal CLI (`vvv-app`), the
//! in-GUI command prompt (`vvv-ui`), and later MCP.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::datetime::{EpochUnit, Zone};
use crate::profile::{OnError, ParsingProfile};
use crate::{
    Anchor, Annotation, AxisKind, AxisStyle, AxisView, ChartStyle, Color, CoreState, Dataset,
    KeyKind, LineStyle, MarkKind, NamedSeries, Presentation, TableColumns, ViewAxis, ViewMode,
    ViewState, Viewport, YAxis,
};

/// Catalog grouping shown by `help`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// Loading, saving, and sessions.
    DataSession,
    /// Ranges, zoom, and panning.
    Viewport,
    /// Logical-coordinate annotations.
    Annotations,
    /// Chart-level and per-series presentation.
    ChartSeries,
    /// Introspection and application control.
    Control,
}

impl Category {
    /// Human-readable category name.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::DataSession => "Data & Session",
            Self::Viewport => "Viewport & Navigation",
            Self::Annotations => "Logical Annotations",
            Self::ChartSeries => "Chart & Series",
            Self::Control => "Introspection & Control",
        }
    }
}

/// Metadata for one command: name, aliases, syntax, summary, category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSpec {
    /// Canonical lowercase command name.
    pub name: &'static str,
    /// Alternative names, matched case-insensitively.
    pub aliases: &'static [&'static str],
    /// Argument syntax shown in help and completion.
    pub syntax: &'static str,
    /// Short description; the first line is the catalog description, and any
    /// following lines are shown only by `help <command>` (e.g. an option
    /// summary).
    pub summary: &'static str,
    /// Catalog grouping.
    pub category: Category,
}

/// The Stage 1 command catalog.
pub const CATALOG: [CommandSpec; 20] = [
    CommandSpec {
        name: "open",
        aliases: &["o"],
        syntax: "open <path> [key=value ...]",
        summary: concat!(
            "Load a local CSV dataset and reset the viewport.\n",
            "Options: profile=<name> (saved profile; exclusive with inline options) or ",
            "delimiter=<char>, comment=<char>, trim=<bool>, header=<bool>, ",
            "datetime-column=<col>, datetime-format=<template>, zone=<zone>, epoch=<s|ms>, ",
            "x=<col>, x-kind=<kind>, y=<cols>, ohlc=<cols>, volume=<col>, exclude=<cols>, ",
            "number-locale=<locale>, on-error=<abort|ignore>.",
        ),
        category: Category::DataSession,
    },
    CommandSpec {
        name: "save",
        aliases: &["w"],
        syntax: "save [path]",
        summary: "Save annotations and session state next to the dataset.",
        category: Category::DataSession,
    },
    CommandSpec {
        name: "load-session",
        aliases: &[],
        syntax: "load-session <path>",
        summary: "Restore annotations and viewport state from a session file.",
        category: Category::DataSession,
    },
    CommandSpec {
        name: "profile-save",
        aliases: &["ps"],
        syntax: "profile-save <name>",
        summary: "Save the active parsing profile under a name.",
        category: Category::DataSession,
    },
    CommandSpec {
        name: "profile-list",
        aliases: &["pl"],
        syntax: "profile-list",
        summary: "List saved parsing profiles.",
        category: Category::DataSession,
    },
    CommandSpec {
        name: "profile-delete",
        aliases: &["pd"],
        syntax: "profile-delete <name>",
        summary: "Delete a saved parsing profile.",
        category: Category::DataSession,
    },
    CommandSpec {
        name: "range",
        aliases: &["r"],
        syntax: "range <min> <max> [axis=<id>]",
        summary: concat!(
            "Set the visible domain range on one axis; switches that axis to manual.\n",
            "Options: axis=<x|left|right> (default x).",
        ),
        category: Category::Viewport,
    },
    CommandSpec {
        name: "zoom",
        aliases: &["z"],
        syntax: "zoom <factor> [axis=<id>]",
        summary: concat!(
            "Zoom one axis around its center (`> 1.0` zooms in, `< 1.0` zooms out).\n",
            "Options: axis=<x|left|right> (default x).",
        ),
        category: Category::Viewport,
    },
    CommandSpec {
        name: "pan",
        aliases: &["p"],
        syntax: "pan <dx> [dy] [axis=<id>]",
        summary: concat!(
            "Shift the visible viewport by logical delta `dx` (and optional `dy`).\n",
            "On a timestamp X axis `dx` may be a duration (`30m`, `2h`, `1d5h32m`, `-2h30m`).\n",
            "Options: axis=<left|right>; required with `dy`, defaults to right.",
        ),
        category: Category::Viewport,
    },
    CommandSpec {
        name: "fit",
        aliases: &[],
        syntax: "fit [axes=<id>[,<id>...]]",
        summary: concat!(
            "Fit the selected axes to the visible series as drawn and make them automatic.\n",
            "Options: axes=<all|x|left|right|y> (comma-separated; default all).",
        ),
        category: Category::Viewport,
    },
    CommandSpec {
        name: "view",
        aliases: &[],
        syntax: "view axis=<id> mode=<auto|manual>",
        summary: concat!(
            "Switch one axis between automatic and manual without changing its range.\n",
            "Options: axis=<x|left|right>, mode=<auto|manual>.",
        ),
        category: Category::Viewport,
    },
    CommandSpec {
        name: "vline",
        aliases: &["vl"],
        syntax: "vline <x> [label=<text>] [axis=x]",
        summary: concat!(
            "Place a vertical marker line at logical coordinate `x`.\n",
            "Options: label=<text> (quote text with spaces); axis=x (the only axis).",
        ),
        category: Category::Annotations,
    },
    CommandSpec {
        name: "hline",
        aliases: &["hl"],
        syntax: "hline <y> [label=<text>] [axis=left|right]",
        summary: concat!(
            "Place a horizontal marker line at logical coordinate `y`.\n",
            "Options: label=<text>; axis=<left|right> (default right).",
        ),
        category: Category::Annotations,
    },
    CommandSpec {
        name: "zone",
        aliases: &["zn"],
        syntax: "zone <x1> <x2> [label=<text>] [axis=x]",
        summary: concat!(
            "Highlight a logical X interval `[x1, x2]`.\n",
            "Options: label=<text>; axis=x (the only axis).",
        ),
        category: Category::Annotations,
    },
    CommandSpec {
        name: "clear-annotations",
        aliases: &["ca"],
        syntax: "clear-annotations",
        summary: "Remove all user annotations from the active state.",
        category: Category::Annotations,
    },
    CommandSpec {
        name: "chart",
        aliases: &["c"],
        syntax: "chart [axes=<selector>] [series=<ref>] [key=value ...]",
        summary: concat!(
            "Set chart-level and per-series presentation.\n",
            "Chart options: axes=<all|x|left|right|y> (comma-separated), axis=<bool|auto>, ",
            "axis-line=<bool|auto>, grid=<bool|auto>, volume=<bool> (OHLC only). Series options: ",
            "series=<name|n> (comma-separated), ",
            "mark=<line|area|scatter|bars|candles|ohlc-bars>, ",
            "color=<#rrggbb[,<#rrggbb>]|empty>, line-width=<n>, marker-size=<n>, line-style=<solid|dashed|dotted>, ",
            "fill-alpha=<0..1>, base=<n>, step=<bool>, ",
            "y-axis=<left|right>, log=<bool>, stack=<name|empty> (bars/area), visible=<bool>, ",
            "band=<0..=1>.",
        ),
        category: Category::ChartSeries,
    },
    CommandSpec {
        name: "status",
        aliases: &["info"],
        syntax: "status",
        summary: "Report dataset, axis, point count, viewport bounds, and annotations.",
        category: Category::Control,
    },
    CommandSpec {
        name: "table",
        aliases: &["t"],
        syntax: "table [key=value ...]",
        summary: concat!(
            "Toggle the read-only data-table panel.\n",
            "Options: numbers=<bool>, pad=<n> (>= 1), hide=<columns> (empty shows all), ",
            "search=<text> (empty clears); bare `table` toggles, options imply shown.",
        ),
        category: Category::Control,
    },
    CommandSpec {
        name: "help",
        aliases: &["?"],
        syntax: "help [command]",
        summary: "List available commands or show one command in detail.",
        category: Category::Control,
    },
    CommandSpec {
        name: "quit",
        aliases: &["q"],
        syntax: "quit",
        summary: "Exit the application or terminate stdin batch execution.",
        category: Category::Control,
    },
];

/// The static command catalog.
#[must_use]
pub fn catalog() -> &'static [CommandSpec] {
    &CATALOG
}

/// Finds a command by canonical name or alias, case-insensitively.
#[must_use]
pub fn find(name: &str) -> Option<&'static CommandSpec> {
    CATALOG.iter().find(|spec| {
        spec.name.eq_ignore_ascii_case(name)
            || spec
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(name))
    })
}

const CATEGORY_ORDER: [Category; 5] = [
    Category::DataSession,
    Category::Viewport,
    Category::Annotations,
    Category::ChartSeries,
    Category::Control,
];

/// Renders the whole catalog as category sections with aligned columns.
fn help_catalog_message(commands: &[&'static CommandSpec]) -> String {
    let width = commands
        .iter()
        .map(|spec| spec.syntax.len())
        .max()
        .unwrap_or(0);
    let mut text = String::new();
    for category in CATEGORY_ORDER {
        let section: Vec<_> = commands
            .iter()
            .copied()
            .filter(|spec| spec.category == category)
            .collect();
        if section.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(category.label());
        for spec in section {
            text.push('\n');
            text.push_str("  ");
            text.push_str(spec.syntax);
            for _ in 0..width.saturating_sub(spec.syntax.len()) + 2 {
                text.push(' ');
            }
            text.push_str(spec.summary.lines().next().unwrap_or(spec.summary));
        }
    }
    text
}

/// Renders one catalog entry with its option summary, aliases and category.
fn help_detail_message(spec: &CommandSpec) -> String {
    let mut text = String::from(spec.syntax);
    for line in spec.summary.lines() {
        text.push_str("\n  ");
        text.push_str(line);
    }
    if !spec.aliases.is_empty() {
        text.push_str("\n  aliases: ");
        text.push_str(&spec.aliases.join(", "));
    }
    text.push_str("\n  category: ");
    text.push_str(spec.category.label());
    text
}

/// Error from parsing or executing a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    /// Lexical or grammar error.
    Parse(String),
    /// Unknown command or invalid argument for a known command.
    Execution(String),
}

impl CommandError {
    fn parse(message: impl Into<String>) -> Self {
        Self::Parse(message.into())
    }

    fn execution(message: impl Into<String>) -> Self {
        Self::Execution(message.into())
    }

    fn with_line(self, line: usize) -> Self {
        match self {
            Self::Parse(message) => Self::Parse(format!("line {line}: {message}")),
            Self::Execution(message) => Self::Execution(format!("line {line}: {message}")),
        }
    }

    /// Whether this error was caused by an unknown command name.
    #[must_use]
    pub fn is_unknown_command(&self) -> bool {
        matches!(self, Self::Execution(message) if message.contains("unknown command: "))
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(message) | Self::Execution(message) => f.write_str(message),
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
            options.insert(key.to_ascii_lowercase(), value.to_string());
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
    /// Active dataset path.
    pub dataset: Option<PathBuf>,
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
}

/// Structured help payload for the `help` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpReport {
    /// Requested command name or alias, if any.
    pub query: Option<String>,
    /// Matching catalog entries (the whole catalog without a query).
    pub commands: Vec<&'static CommandSpec>,
}

/// Optional structured payload accompanying a command message.
#[derive(Debug, Clone, PartialEq)]
pub enum Payload {
    /// Result of `status`.
    Status(StatusReport),
    /// Result of `help`.
    Help(HelpReport),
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
    fn new(message: String) -> Self {
        Self {
            message,
            payload: None,
            effects: Effects::default(),
        }
    }

    fn with_effects(message: String, effects: Effects) -> Self {
        Self {
            message,
            payload: None,
            effects,
        }
    }
}

impl CoreState {
    /// Executes one command line against this state.
    ///
    /// # Errors
    ///
    /// [`CommandError`] for parse errors, unknown commands, and invalid
    /// arguments.
    pub fn execute(&mut self, line: &str) -> Result<CommandOutput, CommandError> {
        let command = parse(line)?;
        let spec = find(&command.name)
            .ok_or_else(|| CommandError::execution(format!("unknown command: {}", command.name)))?;
        let output = self.execute_command(spec, &command)?;
        self.generation = self.generation.wrapping_add(1);
        Ok(output)
    }

    /// Executes `;`-separated commands in order.
    ///
    /// Errors are returned in place and do not stop the sequence; a command
    /// that requests quit ends it.
    pub fn execute_sequence(&mut self, line: &str) -> Vec<Result<CommandOutput, CommandError>> {
        let mut results = Vec::new();
        for part in split_sequence(line) {
            let result = self.execute(part);
            let quit = result.as_ref().is_ok_and(|output| output.effects.quit);
            results.push(result);
            if quit {
                break;
            }
        }
        results
    }

    /// Executes a multi-line script, skipping blank lines and `#` comments.
    ///
    /// Stops after a command that requests quit.
    ///
    /// # Errors
    ///
    /// The first [`CommandError`], prefixed with its line number.
    pub fn execute_script(&mut self, script: &str) -> Result<Vec<CommandOutput>, CommandError> {
        let mut outputs = Vec::new();
        for (index, line) in script.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let output = self
                .execute(trimmed)
                .map_err(|error| error.with_line(index + 1))?;
            let quit = output.effects.quit;
            outputs.push(output);
            if quit {
                break;
            }
        }
        Ok(outputs)
    }

    fn execute_command(
        &mut self,
        spec: &CommandSpec,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        match spec.name {
            "open" => self.command_open(command),
            "profile-save" => self.command_profile_save(command),
            "profile-list" => self.command_profile_list(),
            "profile-delete" => self.command_profile_delete(command),
            "save" => self.command_save(command),
            "load-session" => self.command_load_session(command),
            "range" => self.command_range(command),
            "zoom" => self.command_zoom(command),
            "pan" => self.command_pan(command),
            "fit" => self.command_fit(command),
            "view" => self.command_view(command),
            "vline" => self.command_vline(command),
            "hline" => self.command_hline(command),
            "zone" => self.command_zone(command),
            "clear-annotations" => self.command_clear_annotations(),
            "chart" => self.command_chart(command),
            "status" => Ok(self.command_status()),
            "table" => self.command_table(command),
            "help" => self.command_help(command),
            "quit" => Ok(CommandOutput::with_effects(
                "quit".to_string(),
                Effects {
                    quit: true,
                    ..Effects::default()
                },
            )),
            other => Err(CommandError::execution(format!(
                "command `{other}` is not implemented"
            ))),
        }
    }

    fn command_open(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        let raw = required_arg(command, 0, "<path>")?;
        let path = PathBuf::from(raw);
        let profile = self.resolve_open_profile(&command.options)?;

        let (mut dataset, summary, table) = match &profile {
            Some(profile) => {
                let parsed = crate::csv::load_with_profile(&path, profile)
                    .map_err(|error| CommandError::execution(format!("open: {error}")))?;
                (parsed.dataset, Some(parsed.summary), parsed.table)
            }
            None => {
                let (series, table) = crate::csv::load_with_table(&path)
                    .map_err(|error| CommandError::execution(format!("open: {error}")))?;
                (
                    Dataset::new(String::new(), vec![NamedSeries::new("values", series)]),
                    None,
                    table,
                )
            }
        };
        dataset.name = dataset_name(&path);
        if dataset.has_bars()
            && let Some(named) = dataset
                .series
                .iter_mut()
                .find(|named| named.series.is_ohlc())
        {
            named.presentation.mark = MarkKind::Candles;
        }
        let range = dataset.bounds().ok_or_else(|| {
            CommandError::execution(format!("open: {}: no data rows", path.display()))
        })?;

        self.dataset = Some(path.clone());
        self.session_path = None;
        self.data = Some(dataset);
        self.table = table;
        self.columns = TableColumns::all_visible(self.table.columns.len());
        self.table_search.clear();
        self.profile = profile;
        self.data_generation = self.data_generation.wrapping_add(1);
        self.touch_presentation();
        self.view = ViewState::auto_from_viewport(fitted(range));
        self.touch_viewport();
        self.annotations.clear();
        self.touch_annotations();

        let mut message = format!("opened {}", path.display());
        if let Some(summary) = summary
            && summary.skipped > 0
        {
            message.push_str(&format!("\n{summary}"));
        }
        Ok(CommandOutput::with_effects(
            message,
            Effects {
                viewport_dirty: true,
                annotations_dirty: true,
                quit: false,
            },
        ))
    }

    fn resolve_open_profile(
        &self,
        options: &BTreeMap<String, String>,
    ) -> Result<Option<ParsingProfile>, CommandError> {
        if options.is_empty() {
            return Ok(None);
        }
        if let Some(name) = options.get("profile") {
            if options.len() > 1 {
                return Err(CommandError::execution(
                    "open: profile=<name> cannot be combined with inline options",
                ));
            }
            let profile = crate::profile_store::find_in(&self.profile_store_path(), name)
                .map_err(|error| CommandError::execution(format!("open: {error}")))?
                .ok_or_else(|| {
                    CommandError::execution(format!("open: unknown profile `{name}`"))
                })?;
            return Ok(Some(profile));
        }
        profile_from_options(options).map(Some)
    }

    fn profile_store_path(&self) -> PathBuf {
        self.profile_store
            .clone()
            .unwrap_or_else(crate::profile_store::path)
    }

    fn command_profile_save(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        let name = required_arg(command, 0, "<name>")?.to_string();
        let mut profile = self.profile.clone().ok_or_else(|| {
            CommandError::execution(
                "profile-save: no active profile; open with options or profile=<name> first",
            )
        })?;
        profile.name.clone_from(&name);
        if profile.id.is_empty() {
            profile.id = crate::profile_store::new_id();
        }
        crate::profile_store::upsert_at(&self.profile_store_path(), profile.clone())
            .map_err(|error| CommandError::execution(format!("profile-save: {error}")))?;
        self.profile = Some(profile);
        Ok(CommandOutput::new(format!("saved profile `{name}`")))
    }

    fn command_profile_list(&self) -> Result<CommandOutput, CommandError> {
        let profiles = crate::profile_store::load_from(&self.profile_store_path())
            .map_err(|error| CommandError::execution(format!("profile-list: {error}")))?;
        let message = if profiles.is_empty() {
            "no saved profiles".to_string()
        } else {
            let mut text = String::from("saved profiles:");
            for profile in &profiles {
                text.push_str(&format!("\n  {}", profile.name));
            }
            text
        };
        Ok(CommandOutput::new(message))
    }

    fn command_profile_delete(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        let name = required_arg(command, 0, "<name>")?;
        let removed = crate::profile_store::delete_at(&self.profile_store_path(), name)
            .map_err(|error| CommandError::execution(format!("profile-delete: {error}")))?;
        if !removed {
            return Err(CommandError::execution(format!(
                "profile-delete: unknown profile `{name}`"
            )));
        }
        if self
            .profile
            .as_ref()
            .is_some_and(|profile| profile.name == name)
        {
            self.profile = None;
        }
        Ok(CommandOutput::new(format!("deleted profile `{name}`")))
    }

    fn command_save(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        let path = match command.positional.first() {
            Some(raw) if !raw.is_empty() => PathBuf::from(raw),
            _ => self
                .dataset
                .as_ref()
                .map(|dataset| dataset.with_extension("session.vvv"))
                .ok_or_else(|| {
                    CommandError::execution("save: no dataset open; pass a session path")
                })?,
        };
        crate::session::save(self, &path)
            .map_err(|error| CommandError::execution(format!("save: {error}")))?;
        self.session_path = Some(path.clone());
        Ok(CommandOutput::new(format!("saved {}", path.display())))
    }

    fn command_load_session(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        let path = PathBuf::from(required_arg(command, 0, "<path>")?);
        crate::session::load(self, &path)
            .map_err(|error| CommandError::execution(format!("load-session: {error}")))?;
        self.session_path = Some(path.clone());
        Ok(CommandOutput::with_effects(
            format!("loaded session {}", path.display()),
            Effects {
                viewport_dirty: true,
                annotations_dirty: true,
                ..Effects::default()
            },
        ))
    }

    fn command_range(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axis"])?;
        let axis = axis_option(command)?.unwrap_or(ViewAxis::X);
        if self.is_ohlc() && axis == ViewAxis::Left {
            return Err(ohlc_left_axis_error("range"));
        }
        let min_raw = required_arg(command, 0, "<min>")?;
        let max_raw = required_arg(command, 1, "<max>")?;
        let (min, max) = if axis == ViewAxis::X {
            (
                self.parse_x_coordinate("range", min_raw, "<min>")?,
                self.parse_x_coordinate("range", max_raw, "<max>")?,
            )
        } else {
            (
                number_arg(command, 0, "<min>")?,
                number_arg(command, 1, "<max>")?,
            )
        };
        if min >= max {
            return Err(CommandError::execution(
                "range: <min> must be less than <max>",
            ));
        }
        *self.view.axis_mut(axis) = AxisView::manual(min, max);
        self.touch_viewport();
        let range = if axis == ViewAxis::X {
            format!("[{}, {}]", self.format_x(min), self.format_x(max))
        } else {
            format!("[{min}, {max}]")
        };
        Ok(CommandOutput::with_effects(
            format!("range set to {range} on {axis}"),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }

    fn command_zoom(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axis"])?;
        let factor = number_arg(command, 0, "<factor>")?;
        if factor <= 0.0 {
            return Err(CommandError::execution(
                "zoom: <factor> must be greater than 0",
            ));
        }
        let axis = axis_option(command)?.unwrap_or(ViewAxis::X);
        if self.is_ohlc() && axis == ViewAxis::Left {
            return Err(ohlc_left_axis_error("zoom"));
        }
        let current = self.view.axis(axis);
        let center = (current.min + current.max) / 2.0;
        let half_span = (current.max - current.min) / factor / 2.0;
        let (min, max) = (center - half_span, center + half_span);
        *self.view.axis_mut(axis) = AxisView::manual(min, max);
        self.touch_viewport();
        let range = if axis == ViewAxis::X {
            format!("[{}, {}]", self.format_x(min), self.format_x(max))
        } else {
            format!("[{min}, {max}]")
        };
        Ok(CommandOutput::with_effects(
            format!("zoom {factor} applied on {axis}; range {range}"),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }

    fn command_pan(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axis"])?;
        let dx_raw = required_arg(command, 0, "<dx>")?;
        let dx = self.parse_x_delta("pan", dx_raw, "<dx>")?;
        let dy = if command.positional.len() > 1 {
            Some(number_arg(command, 1, "[dy]")?)
        } else {
            None
        };
        let y_axis = match axis_option(command)? {
            Some(ViewAxis::Left) => Some(YAxis::Left),
            Some(ViewAxis::Right) => Some(YAxis::Right),
            Some(ViewAxis::X) => {
                return Err(CommandError::execution(
                    "pan: axis=x cannot take dy; use axis=left or axis=right",
                ));
            }
            None => None,
        };
        if self.is_ohlc() && y_axis == Some(YAxis::Left) {
            return Err(ohlc_left_axis_error("pan"));
        }
        if command.options.contains_key("axis") && dy.is_none() {
            return Err(CommandError::execution("pan: axis= requires a dy argument"));
        }
        let target = y_axis.or(dy.map(|_| YAxis::Right));
        if dx != 0.0 {
            let view = self.view.x;
            self.view.x = AxisView::manual(view.min + dx, view.max + dx);
        }
        if let (Some(dy), Some(target)) = (dy, target)
            && dy != 0.0
        {
            let axis = match target {
                YAxis::Left => ViewAxis::Left,
                YAxis::Right => ViewAxis::Right,
            };
            let view = self.view.axis(axis);
            *self.view.axis_mut(axis) = AxisView::manual(view.min + dy, view.max + dy);
        }
        self.touch_viewport();
        Ok(CommandOutput::with_effects(
            format!(
                "panned by dx={} dy={}",
                self.format_x_delta(dx),
                dy.unwrap_or(0.0)
            ),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }

    fn command_fit(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axes"])?;
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "fit: unexpected argument(s) `{}`; options are key=value",
                command.positional.join(" ")
            )));
        }
        let selectors = match command.options.get("axes") {
            Some(value) => parse_axes_targets("fit", value)?,
            None => vec![AxesSelector::All],
        };
        if self.is_ohlc() && selectors.contains(&AxesSelector::Left) {
            return Err(CommandError::execution(
                "fit: the left value axis is not available on OHLC datasets; use axes=all, axes=x or axes=right",
            ));
        }
        let mut axes: Vec<ViewAxis> = Vec::new();
        for selector in &selectors {
            for axis in selector.view_axes() {
                if !axes.contains(&axis) {
                    axes.push(axis);
                }
            }
        }
        if self.is_ohlc() {
            axes.retain(|axis| *axis != ViewAxis::Left);
        }

        let display = self.data.as_ref().map(|dataset| {
            (
                dataset.display_x_bounds(),
                dataset.display_y_bounds(YAxis::Left),
                dataset.display_y_bounds(YAxis::Right),
            )
        });
        for axis in &axes {
            let range = match (axis, &display) {
                (_, None) => None,
                (ViewAxis::X, Some((x, _, _))) => *x,
                (ViewAxis::Left, Some((_, left, _))) => *left,
                (ViewAxis::Right, Some((_, _, right))) => *right,
            };
            let (min, max) = range.map_or((0.0, 1.0), fit_range);
            *self.view.axis_mut(*axis) = AxisView {
                mode: ViewMode::Auto,
                min,
                max,
            };
        }
        self.touch_viewport();
        let names: Vec<&str> = axes.iter().map(|axis| axis.as_str()).collect();
        Ok(CommandOutput::with_effects(
            format!("fit {}", names.join(",")),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }

    fn command_view(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["axis", "mode"])?;
        if !command.positional.is_empty() {
            return Err(CommandError::execution(
                "view: takes no positional arguments; use axis=<id> mode=<auto|manual>",
            ));
        }
        let axis_raw = command
            .options
            .get("axis")
            .ok_or_else(|| CommandError::execution("view: missing axis=<x|left|right>"))?;
        let axis = parse_single_axis("view", axis_raw)?;
        if self.is_ohlc() && axis == ViewAxis::Left {
            return Err(ohlc_left_axis_error("view"));
        }
        let mode_raw = command
            .options
            .get("mode")
            .ok_or_else(|| CommandError::execution("view: missing mode=<auto|manual>"))?;
        let mode = ViewMode::from_token(mode_raw).ok_or_else(|| {
            CommandError::execution(format!(
                "view: unknown mode `{mode_raw}`; expected auto or manual"
            ))
        })?;
        self.view.axis_mut(axis).mode = mode;
        self.touch_viewport();
        Ok(CommandOutput::with_effects(
            format!("view {axis} {mode}"),
            Effects {
                viewport_dirty: true,
                ..Effects::default()
            },
        ))
    }

    fn command_vline(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["label", "axis"])?;
        let x_raw = required_arg(command, 0, "<x>")?;
        let x = self.parse_x_coordinate("vline", x_raw, "<x>")?;
        if let Some(axis) = axis_option(command)?
            && axis != ViewAxis::X
        {
            return Err(CommandError::execution(
                "vline: axis must be x; vline marks the horizontal axis",
            ));
        }
        self.annotations.push(Annotation::VerticalLine {
            x: self.anchor_x(x),
            label: label_option(command),
        });
        self.touch_annotations();
        Ok(CommandOutput::with_effects(
            format!("vertical line at {}", self.format_x(x)),
            Effects {
                annotations_dirty: true,
                ..Effects::default()
            },
        ))
    }

    fn command_hline(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["label", "axis"])?;
        let y = number_arg(command, 0, "<y>")?;
        let axis = match axis_option(command)? {
            None => YAxis::Right,
            Some(ViewAxis::Left) => YAxis::Left,
            Some(ViewAxis::Right) => YAxis::Right,
            Some(ViewAxis::X) => {
                return Err(CommandError::execution(
                    "hline: axis must be left or right; hline marks a value axis",
                ));
            }
        };
        if self.is_ohlc() && axis == YAxis::Left {
            return Err(ohlc_left_axis_error("hline"));
        }
        self.annotations.push(Annotation::HorizontalLine {
            y,
            axis,
            label: label_option(command),
        });
        self.touch_annotations();
        Ok(CommandOutput::with_effects(
            format!("horizontal line at {y} on {axis}"),
            Effects {
                annotations_dirty: true,
                ..Effects::default()
            },
        ))
    }

    fn command_zone(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["label", "axis"])?;
        let x1_raw = required_arg(command, 0, "<x1>")?;
        let x2_raw = required_arg(command, 1, "<x2>")?;
        let x1 = self.parse_x_coordinate("zone", x1_raw, "<x1>")?;
        let x2 = self.parse_x_coordinate("zone", x2_raw, "<x2>")?;
        if x1 >= x2 {
            return Err(CommandError::execution("zone: <x1> must be less than <x2>"));
        }
        if let Some(axis) = axis_option(command)?
            && axis != ViewAxis::X
        {
            return Err(CommandError::execution(
                "zone: axis must be x; zone marks the horizontal axis",
            ));
        }
        self.annotations.push(Annotation::Zone {
            x1: self.anchor_x(x1),
            x2: self.anchor_x(x2),
            label: label_option(command),
        });
        self.touch_annotations();
        Ok(CommandOutput::with_effects(
            format!("zone [{}, {}]", self.format_x(x1), self.format_x(x2)),
            Effects {
                annotations_dirty: true,
                ..Effects::default()
            },
        ))
    }

    fn command_clear_annotations(&mut self) -> Result<CommandOutput, CommandError> {
        self.annotations.clear();
        self.touch_annotations();
        Ok(CommandOutput::with_effects(
            "annotations cleared".to_string(),
            Effects {
                annotations_dirty: true,
                ..Effects::default()
            },
        ))
    }

    fn command_status(&self) -> CommandOutput {
        let Viewport {
            x_min,
            x_max,
            y_min,
            y_max,
        } = self.viewport();
        let points = self.point_count();
        let series: Vec<String> = self
            .data
            .as_ref()
            .map(|data| data.series_names().map(str::to_string).collect())
            .unwrap_or_default();
        let axis = self.axis_kind();
        let data_range = self.data_range();
        let annotations = self.annotations.len();
        let dataset = self
            .dataset
            .as_ref()
            .map_or_else(|| "<none>".to_string(), |path| path.display().to_string());
        let report = StatusReport {
            dataset: self.dataset.clone(),
            points,
            series: series.clone(),
            axis,
            viewport: self.viewport(),
            view: self.view,
            data_range,
            annotations,
        };
        let axis_label = axis.map_or("<none>", AxisKind::as_str);
        let mut message = format!("dataset: {dataset}\naxis: {axis_label}");
        if !series.is_empty() {
            message.push_str(&format!("\nseries: {}", series.join(", ")));
        }
        if let Some(range) = data_range {
            message.push_str(&format!(
                "\ndata: x [{}, {}] y [{}, {}]",
                self.format_x(range.x_min),
                self.format_x(range.x_max),
                range.y_min,
                range.y_max
            ));
        }
        message.push_str(&format!(
            "\npoints: {points}\nannotations: {annotations}\nviewport: x [{}, {}] y [{y_min}, {y_max}]",
            self.format_x(x_min),
            self.format_x(x_max)
        ));
        let view = self.view;
        if self.is_ohlc() {
            message.push_str(&format!(
                "\nview: x {} [{}, {}] right {} [{}, {}] (left n/a on OHLC)",
                view.x.mode,
                self.format_x(view.x.min),
                self.format_x(view.x.max),
                view.right.mode,
                view.right.min,
                view.right.max
            ));
        } else {
            message.push_str(&format!(
                "\nview: x {} [{}, {}] left {} [{}, {}] right {} [{}, {}]",
                view.x.mode,
                self.format_x(view.x.min),
                self.format_x(view.x.max),
                view.left.mode,
                view.left.min,
                view.left.max,
                view.right.mode,
                view.right.min,
                view.right.max
            ));
        }
        CommandOutput {
            message,
            payload: Some(Payload::Status(report)),
            effects: Effects::default(),
        }
    }

    /// Toggles the data-table side panel; `numbers=`, `pad=` and `search=` set
    /// its options and `hide=` replaces the hidden-column set (bare options
    /// imply the panel is shown).
    fn command_table(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        const HINT: &str =
            "options are key=value, e.g. `table numbers=true pad=3 hide=time search=open`";
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "table: unexpected argument(s) `{}`; {HINT}",
                command.positional.join(" ")
            )));
        }
        if command.options.is_empty() {
            self.show_table = !self.show_table;
            return Ok(CommandOutput::new(if self.show_table {
                "table shown".to_string()
            } else {
                "table hidden".to_string()
            }));
        }

        // Validate every option before changing state so a bad value leaves
        // the panel untouched.
        let mut numbers = None;
        let mut pad = None;
        let mut hide = None;
        let mut search = None;
        for (key, value) in &command.options {
            match key.as_str() {
                "numbers" => numbers = Some(parse_option_bool("table", "numbers", value)?),
                "pad" => {
                    let gap = value
                        .parse::<usize>()
                        .ok()
                        .filter(|&gap| gap >= 1)
                        .ok_or_else(|| {
                            CommandError::execution(format!(
                                "table: pad must be a whole number >= 1, got `{value}`"
                            ))
                        })?;
                    pad = Some(gap);
                }
                "hide" => {
                    if self.table.columns.is_empty() {
                        return Err(CommandError::execution(
                            "table: no dataset; open a file first".to_string(),
                        ));
                    }
                    hide = Some(resolve_hidden_columns(&self.table.columns, value)?);
                }
                "search" => search = Some(value.clone()),
                other => {
                    return Err(CommandError::execution(format!(
                        "table: unknown option `{other}`; {HINT}"
                    )));
                }
            }
        }

        self.show_table = true;
        let mut message = Vec::new();
        if let Some(numbers) = numbers {
            self.set_row_numbers(numbers);
            message.push(if numbers {
                "row numbers on".to_string()
            } else {
                "row numbers off".to_string()
            });
        }
        if let Some(pad) = pad {
            self.table_pad = Some(pad);
            message.push(format!("column gap {pad}"));
        }
        if let Some(hidden) = hide {
            self.columns.set_hidden(&hidden);
            if hidden.is_empty() {
                message.push("all columns visible".to_string());
            } else {
                let names: Vec<&str> = hidden
                    .iter()
                    .map(|&index| self.table.columns[index].as_str())
                    .collect();
                message.push(format!("hidden {}", names.join(",")));
            }
        }
        if let Some(query) = search {
            self.set_table_search(&query);
            if query.is_empty() {
                message.push("search cleared".to_string());
            } else {
                message.push(format!("search `{query}`"));
            }
        }
        Ok(CommandOutput::new(message.join(", ")))
    }

    /// Sets chart-level and per-series presentation from `key=value` options.
    ///
    /// Every value, the target series and the resulting log axis are validated
    /// before any state changes, so a bad command leaves the chart untouched.
    fn command_chart(&mut self, command: &Command) -> Result<CommandOutput, CommandError> {
        const HINT: &str =
            "options are key=value, e.g. `chart grid=false` or `chart series=close mark=bars`";
        const SERIES_KEYS: &str = "mark, color, line-width, marker-size, line-style, fill-alpha, base, step, y-axis, log, stack, visible, band";
        // Keys that stay unavailable on OHLC datasets regardless of the mark.
        const OHLC_BLOCKED_KEYS: &[&str] = &["y-axis", "stack", "band"];
        if !command.positional.is_empty() {
            return Err(CommandError::execution(format!(
                "chart: unexpected argument(s) `{}`; {HINT}",
                command.positional.join(" ")
            )));
        }
        if command.options.is_empty() {
            return Err(CommandError::execution(format!(
                "chart: expected at least one option; {HINT}"
            )));
        }

        let mut axes: Option<Vec<AxesSelector>> = None;
        let mut axis: Option<Option<bool>> = None;
        let mut axis_line: Option<Option<bool>> = None;
        let mut grid: Option<Option<bool>> = None;
        let mut volume: Option<bool> = None;
        let mut series_ref: Option<Vec<String>> = None;
        let mut mark: Option<MarkKind> = None;
        let mut color: Option<(ColorUpdate, ColorUpdate)> = None;
        let mut line_width: Option<f32> = None;
        let mut marker_size: Option<f32> = None;
        let mut line_style: Option<LineStyle> = None;
        let mut fill_alpha: Option<f32> = None;
        let mut base: Option<f64> = None;
        let mut step: Option<bool> = None;
        let mut y_axis: Option<YAxis> = None;
        let mut log: Option<bool> = None;
        let mut stack: Option<Option<String>> = None;
        let mut visible: Option<bool> = None;
        let mut band: Option<f32> = None;

        for (key, value) in &command.options {
            match key.as_str() {
                "axes" => axes = Some(parse_axes_targets("chart", value)?),
                "axis" => axis = Some(parse_option_tristate("chart", "axis", value)?),
                "axis-line" => {
                    axis_line = Some(parse_option_tristate("chart", "axis-line", value)?);
                }
                "grid" => grid = Some(parse_option_tristate("chart", "grid", value)?),
                "volume" => volume = Some(parse_option_bool("chart", "volume", value)?),
                "series" => {
                    let refs = split_list(value);
                    if refs.is_empty() {
                        return Err(CommandError::execution(
                            "chart: series= needs a name or a 1-based series number",
                        ));
                    }
                    series_ref = Some(refs);
                }
                "mark" => {
                    mark = Some(MarkKind::from_token(value).ok_or_else(|| {
                        CommandError::execution(format!(
                            "chart: unknown mark `{value}`; expected line, area, scatter, bars, candles or ohlc-bars"
                        ))
                    })?);
                }
                "color" => color = Some(parse_color_option("chart", value)?),
                "line-width" => line_width = Some(parse_line_width(value)?),
                "marker-size" => marker_size = Some(parse_marker_size(value)?),
                "line-style" => {
                    line_style = Some(LineStyle::from_token(value).ok_or_else(|| {
                        CommandError::execution(format!(
                            "chart: unknown line-style `{value}`; expected solid, dashed or dotted"
                        ))
                    })?);
                }
                "fill-alpha" => fill_alpha = Some(parse_fill_alpha(value)?),
                "base" => base = Some(parse_finite_number("chart", "base", value)?),
                "step" => step = Some(parse_option_bool("chart", "step", value)?),
                "y-axis" => {
                    y_axis = Some(YAxis::from_token(value).ok_or_else(|| {
                        CommandError::execution(format!(
                            "chart: unknown y-axis `{value}`; expected left or right"
                        ))
                    })?);
                }
                "log" => log = Some(parse_option_bool("chart", "log", value)?),
                "stack" => stack = Some((!value.is_empty()).then(|| value.clone())),
                "visible" => visible = Some(parse_option_bool("chart", "visible", value)?),
                "band" => band = Some(parse_band(value)?),
                other => {
                    return Err(CommandError::execution(format!(
                        "chart: unknown option `{other}`; {HINT}"
                    )));
                }
            }
        }

        if self.is_ohlc() {
            let blocked: Vec<&str> = OHLC_BLOCKED_KEYS
                .iter()
                .copied()
                .filter(|key| command.options.contains_key(*key))
                .collect();
            if !blocked.is_empty() {
                let verb = if blocked.len() == 1 { "is" } else { "are" };
                return Err(CommandError::execution(format!(
                    "chart: {} {verb} not applicable to OHLC datasets; supported series options are mark, color, line-width, marker-size, line-style, fill-alpha, base, step, log and visible",
                    blocked.join(", ")
                )));
            }
            // The close-projection-only keys are valid only for the marks the
            // vendor engine actually applies them to. An OHLC dataset has a
            // single series, so the effective mark is the requested one or the
            // current presentation's.
            let current = self
                .data
                .as_ref()
                .and_then(Dataset::first)
                .map_or(MarkKind::Candles, |named| named.presentation.mark);
            let effective = mark.unwrap_or(current);
            // Scatter dots are sized by `marker-size`, not `line-width`.
            if effective == MarkKind::Scatter && line_width.is_some() {
                return Err(CommandError::execution(
                    "chart: line-width is not applicable to scatter marks; use marker-size",
                ));
            }
            if marker_size.is_some() && effective != MarkKind::Scatter {
                return Err(CommandError::execution(
                    "chart: marker-size is only applicable to scatter marks",
                ));
            }
            for (key, allowed) in [
                (
                    "line-width",
                    matches!(effective, MarkKind::Line | MarkKind::Area),
                ),
                (
                    "line-style",
                    matches!(effective, MarkKind::Line | MarkKind::Area),
                ),
                ("step", matches!(effective, MarkKind::Line | MarkKind::Area)),
                ("base", matches!(effective, MarkKind::Area | MarkKind::Bars)),
            ] {
                if command.options.contains_key(key) && !allowed {
                    return Err(CommandError::execution(format!(
                        "chart: {key} is not applicable to mark={} on OHLC datasets",
                        effective.as_str()
                    )));
                }
            }
            if axes
                .as_ref()
                .is_some_and(|selectors| selectors.contains(&AxesSelector::Left))
            {
                return Err(CommandError::execution(
                    "chart: the left value axis is not available on OHLC datasets; use axes=all, axes=x or axes=right",
                ));
            }
        } else if volume.is_some() {
            return Err(CommandError::execution(
                "chart: volume is only available for OHLC datasets",
            ));
        } else if let Some(kind) = mark
            && matches!(kind, MarkKind::Candles | MarkKind::OhlcBars)
        {
            return Err(CommandError::execution(format!(
                "chart: mark={} is only available for OHLC datasets",
                kind.as_str()
            )));
        }

        // `volume` is chart-level but not axis-scoped: it never satisfies an
        // `axes=` selector on its own.
        let has_axis_chart_keys = axis.is_some() || axis_line.is_some() || grid.is_some();
        let has_chart_keys = has_axis_chart_keys || volume.is_some();
        let has_series_keys = mark.is_some()
            || color.is_some()
            || line_width.is_some()
            || marker_size.is_some()
            || line_style.is_some()
            || fill_alpha.is_some()
            || base.is_some()
            || step.is_some()
            || y_axis.is_some()
            || log.is_some()
            || stack.is_some()
            || visible.is_some()
            || band.is_some();

        if series_ref.is_some() && !has_series_keys {
            return Err(CommandError::execution(format!(
                "chart: series= needs at least one series option ({SERIES_KEYS})"
            )));
        }
        if axes.is_some() && !has_axis_chart_keys {
            return Err(CommandError::execution(
                "chart: axes= needs at least one chart option (axis, axis-line, grid)",
            ));
        }

        let mut selectors = axes.clone().unwrap_or_else(|| vec![AxesSelector::All]);
        if self.is_ohlc() {
            for selector in &mut selectors {
                if *selector == AxesSelector::Y {
                    *selector = AxesSelector::Right;
                }
            }
        }
        let mut style = self.chart_style;
        let mut chart_items = Vec::new();
        if axes.is_some() {
            let tokens: Vec<&str> = selectors.iter().map(|selector| selector.token()).collect();
            chart_items.push(format!("axes {}", tokens.join(",")));
        }
        if let Some(value) = axis {
            for selector in &selectors {
                for axis_style in (*selector).axis_styles(&mut style) {
                    axis_style.visible = value;
                }
            }
            chart_items.push(format!("axis {}", tri_state_label(value)));
        }
        if let Some(value) = axis_line {
            for selector in &selectors {
                for axis_style in (*selector).axis_styles(&mut style) {
                    axis_style.line_visible = value;
                }
            }
            chart_items.push(format!("axis-line {}", tri_state_label(value)));
        }
        if let Some(value) = grid {
            for selector in &selectors {
                for axis_style in (*selector).grid_styles(&mut style) {
                    axis_style.grid = value;
                }
            }
            chart_items.push(format!("grid {}", tri_state_label(value)));
        }
        if let Some(value) = volume {
            style.volume = value;
            chart_items.push(format!("volume {value}"));
        }

        let mut series_apply: Vec<(usize, Presentation, String)> = Vec::new();
        if has_series_keys {
            let dataset = self
                .data
                .as_ref()
                .ok_or_else(|| CommandError::execution("chart: no dataset; open a file first"))?;
            let mut targets = match &series_ref {
                Some(refs) => {
                    let mut indices = Vec::with_capacity(refs.len());
                    for reference in refs {
                        let index = resolve_series_ref(dataset, reference)?;
                        if !indices.contains(&index) {
                            indices.push(index);
                        }
                    }
                    indices
                }
                None if dataset.series.len() == 1 => vec![0],
                None => {
                    let names: Vec<&str> = dataset
                        .series
                        .iter()
                        .map(|named| named.name.as_str())
                        .collect();
                    return Err(CommandError::execution(format!(
                        "chart: dataset has {} series; add series=<name|number> ({})",
                        dataset.series.len(),
                        names.join(", ")
                    )));
                }
            };
            targets.sort_unstable();

            // A comma-separated `series=` applies the same series keys to each
            // listed target. `stack` is the only non-Copy value; own it once.
            let stack_set = stack.is_some();
            let stack_value = stack.flatten();

            let mut updates = Vec::with_capacity(targets.len());
            for target in targets {
                let mut presentation = dataset.series[target].presentation.clone();
                let mut series_items = Vec::new();
                if let Some(value) = mark {
                    presentation.mark = value;
                    series_items.push(format!("mark {}", presentation.mark));
                }
                // Scatter sizing is its own key; reject a mixed key before any
                // target is mutated, so a multi-series command stays atomic.
                if line_width.is_some() && presentation.mark == MarkKind::Scatter {
                    return Err(CommandError::execution(
                        "chart: line-width is not applicable to scatter marks; use marker-size",
                    ));
                }
                if marker_size.is_some() && presentation.mark != MarkKind::Scatter {
                    return Err(CommandError::execution(
                        "chart: marker-size is only applicable to scatter marks",
                    ));
                }
                if let Some((up, down)) = color {
                    match up {
                        ColorUpdate::Unchanged => {}
                        ColorUpdate::Clear => {
                            presentation.color = None;
                            series_items.push("color palette".to_string());
                        }
                        ColorUpdate::Set(value) => {
                            presentation.color = Some(value);
                            series_items.push(format!("color {}", value.to_token()));
                        }
                    }
                    match down {
                        ColorUpdate::Unchanged => {}
                        ColorUpdate::Clear => {
                            presentation.down_color = None;
                            series_items.push("down palette".to_string());
                        }
                        ColorUpdate::Set(value) => {
                            presentation.down_color = Some(value);
                            series_items.push(format!("down {}", value.to_token()));
                        }
                    }
                }
                if let Some(value) = line_width {
                    presentation.line_width = value;
                    series_items.push(format!("line-width {value}"));
                }
                if let Some(value) = marker_size {
                    presentation.marker_size = Some(value);
                    series_items.push(format!("marker-size {value}"));
                }
                if let Some(value) = line_style {
                    presentation.line_style = value;
                    series_items.push(format!("line-style {}", presentation.line_style));
                }
                if let Some(value) = fill_alpha {
                    presentation.fill_alpha = Some(value);
                    series_items.push(format!("fill-alpha {value}"));
                }
                if let Some(value) = base {
                    presentation.base = value;
                    series_items.push(format!("base {value}"));
                }
                if let Some(value) = step {
                    presentation.step = value;
                    series_items.push(format!("step {}", presentation.step));
                }
                if let Some(value) = y_axis {
                    presentation.y_axis = value;
                    series_items.push(format!("y-axis {}", presentation.y_axis));
                }
                if let Some(value) = log {
                    presentation.log = value;
                    series_items.push(format!("log {}", presentation.log));
                }
                if stack_set {
                    presentation.stack = stack_value.clone();
                    match &presentation.stack {
                        Some(value) => {
                            let note = match presentation.mark {
                                MarkKind::Bars | MarkKind::Area => "",
                                MarkKind::Line
                                | MarkKind::Scatter
                                | MarkKind::Candles
                                | MarkKind::OhlcBars => " (inactive until mark=bars|area)",
                            };
                            series_items.push(format!("stack {value}{note}"));
                        }
                        None => series_items.push("stack cleared".to_string()),
                    }
                }
                if let Some(value) = visible {
                    presentation.visible = value;
                    series_items.push(format!("visible {}", presentation.visible));
                }
                if let Some(value) = band {
                    presentation.band = Some(value);
                    series_items.push(format!("band {value}"));
                }

                // Stacked bars/areas always grow from 0, so a non-zero base is
                // silently ineffective; say so only when this command touches
                // `base` or `stack`, and only for marks that actually stack.
                let stacking_mark = matches!(presentation.mark, MarkKind::Bars | MarkKind::Area);
                if (base.is_some() || stack_set)
                    && stacking_mark
                    && presentation.stack.is_some()
                    && presentation.base != 0.0
                {
                    series_items.push(format!(
                        "base {} ignored while stacked (stacks start at 0)",
                        presentation.base
                    ));
                }

                let name = dataset.series[target].name.clone();
                updates.push((
                    target,
                    presentation,
                    format!("series {name}: {}", series_items.join(", ")),
                ));
            }

            validate_log_conflicts(dataset, &updates)?;
            series_apply = updates;
        }

        let mut parts = Vec::new();
        if has_chart_keys {
            parts.push(format!("chart {}", chart_items.join(", ")));
        }
        for (target, presentation, message) in series_apply {
            if !self.set_series_presentation(target, presentation) {
                return Err(CommandError::execution(
                    "chart: series disappeared before it could be updated",
                ));
            }
            parts.push(message);
        }
        if has_chart_keys {
            self.set_chart_style(style);
        }
        Ok(CommandOutput::new(parts.join("; ")))
    }

    /// Parses an X coordinate as Unix seconds or, on a timestamp domain, an
    /// ISO-8601 datetime.
    fn parse_x_coordinate(
        &self,
        command: &str,
        raw: &str,
        what: &str,
    ) -> Result<f64, CommandError> {
        let timestamp = self.domain_key() == Some(KeyKind::Timestamp);
        if timestamp && let Some(seconds) = crate::datetime::parse_iso8601(raw) {
            return Ok(seconds);
        }
        let expected = if timestamp {
            "Unix seconds or an ISO-8601 datetime"
        } else {
            "a number"
        };
        raw.parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| {
                CommandError::execution(format!(
                    "{command}: invalid {what} `{raw}`; expected {expected}"
                ))
            })
    }

    /// Parses a horizontal pan delta as seconds or, on a timestamp domain, a
    /// duration such as `30m`, `2h`, `1d5h32m` or `-2h30m`.
    fn parse_x_delta(&self, command: &str, raw: &str, what: &str) -> Result<f64, CommandError> {
        let timestamp = self.domain_key() == Some(KeyKind::Timestamp);
        if timestamp && let Some(seconds) = parse_duration(raw) {
            return Ok(seconds);
        }
        let expected = if timestamp {
            "seconds or a duration like 30m, 2h, 1d5h32m"
        } else {
            "a number"
        };
        raw.parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| {
                CommandError::execution(format!(
                    "{command}: invalid {what} `{raw}`; expected {expected}"
                ))
            })
    }

    /// Formats an X coordinate as UTC ISO-8601 on a timestamp domain, else as
    /// a plain number.
    fn format_x(&self, value: f64) -> String {
        if self.domain_key() == Some(KeyKind::Timestamp) {
            crate::datetime::format_iso8601(value)
        } else {
            format!("{value}")
        }
    }

    /// Formats an X delta (a pan distance) as a duration on a timestamp
    /// domain; a delta must not be printed as an absolute date.
    fn format_x_delta(&self, seconds: f64) -> String {
        if self.domain_key() != Some(KeyKind::Timestamp) {
            return format!("{seconds}");
        }
        let sign = if seconds < 0.0 { "-" } else { "" };
        let abs = seconds.abs();
        if abs.fract() > f64::EPSILON {
            return format!("{sign}{abs}s");
        }
        let mut remainder = abs as u64;
        let mut out = String::new();
        for (unit, scale) in [
            ("w", 604_800_u64),
            ("d", 86_400),
            ("h", 3_600),
            ("m", 60),
            ("s", 1),
        ] {
            let count = remainder / scale;
            if count > 0 {
                out.push_str(&count.to_string());
                out.push_str(unit);
                remainder %= scale;
            }
        }
        if out.is_empty() {
            out.push_str("0s");
        }
        format!("{sign}{out}")
    }

    fn anchor_x(&self, x: f64) -> Anchor {
        match self.domain_key() {
            Some(KeyKind::Timestamp) => Anchor::Timestamp(x as i64),
            Some(KeyKind::Category) => {
                let key = if x >= 0.0 {
                    self.series()
                        .and_then(|series| series.categories().get(x as usize))
                        .cloned()
                } else {
                    None
                };
                key.map_or_else(|| Anchor::Category(format!("{x}")), Anchor::Category)
            }
            Some(KeyKind::Number) | None => Anchor::Continuous(x),
        }
    }

    fn is_ohlc(&self) -> bool {
        self.data.as_ref().is_some_and(crate::Dataset::has_bars)
    }

    fn touch_viewport(&mut self) {
        self.viewport_revision = self.viewport_revision.wrapping_add(1);
    }

    fn touch_annotations(&mut self) {
        self.annotations_generation = self.annotations_generation.wrapping_add(1);
    }

    fn command_help(&self, command: &Command) -> Result<CommandOutput, CommandError> {
        let query = command.positional.first().cloned();
        let commands = match &query {
            Some(name) => {
                let spec = find(name).ok_or_else(|| {
                    CommandError::execution(format!("help: unknown command `{name}`"))
                })?;
                vec![spec]
            }
            None => catalog().iter().collect(),
        };
        let message = match commands.as_slice() {
            [spec] if query.is_some() => help_detail_message(spec),
            _ => help_catalog_message(&commands),
        };
        Ok(CommandOutput {
            message,
            payload: Some(Payload::Help(HelpReport { query, commands })),
            effects: Effects::default(),
        })
    }
}

fn profile_from_options(
    options: &BTreeMap<String, String>,
) -> Result<ParsingProfile, CommandError> {
    let mut profile = ParsingProfile::default();
    for (key, value) in options {
        match key.as_str() {
            "delimiter" => profile.format.delimiter = Some(value.clone()),
            "header" => profile.format.header = parse_option_bool("open", "header", value)?,
            "comment" => profile.format.comment = parse_option_char("comment", value)?,
            "trim" => profile.format.trim = parse_option_bool("open", "trim", value)?,
            "datetime-column" => profile.datetime.column = Some(value.clone()),
            "datetime-format" => profile.datetime.format = Some(value.clone()),
            "zone" => {
                profile.datetime.zone = Zone::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!("open: unknown zone `{value}`"))
                })?;
            }
            "epoch" => {
                profile.datetime.epoch = Some(EpochUnit::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!("open: unknown epoch unit `{value}`"))
                })?);
            }
            "x" => profile.x.column = Some(value.clone()),
            "x-kind" => {
                profile.x.kind = Some(AxisKind::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!("open: unknown axis kind `{value}`"))
                })?);
            }
            "y" => profile.y = split_list(value),
            "ohlc" => {
                let columns = split_list(value);
                if columns.len() != 4 {
                    return Err(CommandError::execution(
                        "open: ohlc= needs exactly four columns (open,high,low,close)",
                    ));
                }
                profile.ohlc = columns;
            }
            "volume" => profile.volume = (!value.is_empty()).then(|| value.clone()),
            "exclude" => profile.exclude = split_list(value),
            "number-locale" => {
                profile.number_locale = (!value.is_empty()).then(|| value.clone());
            }
            "on-error" => {
                profile.on_error = OnError::from_token(value).ok_or_else(|| {
                    CommandError::execution(format!("open: unknown on-error mode `{value}`"))
                })?;
            }
            other => {
                return Err(CommandError::execution(format!(
                    "open: unknown option `{other}`"
                )));
            }
        }
    }
    if profile.volume.is_some() && profile.ohlc.is_empty() {
        return Err(CommandError::execution(
            "open: volume= requires ohlc= with four columns",
        ));
    }
    if !profile.ohlc.is_empty() && !profile.y.is_empty() {
        return Err(CommandError::execution(
            "open: ohlc= cannot be combined with y=",
        ));
    }
    Ok(profile)
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

/// Data-table `hide=` value: exact column names or 1-based column numbers.
fn resolve_hidden_columns(columns: &[String], value: &str) -> Result<Vec<usize>, CommandError> {
    let mut hidden = Vec::new();
    for token in value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        let index = crate::csv::resolve_column_ref(token, Some(columns), columns.len())
            .map_err(|message| CommandError::execution(format!("table: {message}")))?;
        hidden.push(index);
    }
    hidden.sort_unstable();
    hidden.dedup();
    Ok(hidden)
}

fn parse_option_bool(command: &str, key: &str, value: &str) -> Result<bool, CommandError> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        _ => Err(CommandError::execution(format!(
            "{command}: {key} must be true or false, got `{value}`"
        ))),
    }
}

/// Tri-state chart option: `auto` is `None`, otherwise the boolean synonyms.
fn parse_option_tristate(
    command: &str,
    key: &str,
    value: &str,
) -> Result<Option<bool>, CommandError> {
    match value.to_ascii_lowercase().as_str() {
        "auto" => Ok(None),
        "true" | "1" | "yes" => Ok(Some(true)),
        "false" | "0" | "no" => Ok(Some(false)),
        _ => Err(CommandError::execution(format!(
            "{command}: {key} must be true, false or auto, got `{value}`"
        ))),
    }
}

fn parse_line_width(value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|width| width.is_finite() && *width > 0.0)
        .ok_or_else(|| {
            CommandError::execution(format!(
                "chart: line-width must be a finite number > 0, got `{value}`"
            ))
        })
}

fn parse_marker_size(value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|size| size.is_finite() && *size > 0.0)
        .ok_or_else(|| {
            CommandError::execution(format!(
                "chart: marker-size must be a finite number > 0, got `{value}`"
            ))
        })
}

/// Area fill opacity: a finite number in `0..=1`.
fn parse_fill_alpha(value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|alpha| alpha.is_finite() && (0.0..=1.0).contains(alpha))
        .ok_or_else(|| {
            CommandError::execution(format!(
                "chart: fill-alpha must be a finite number in 0..=1, got `{value}`"
            ))
        })
}

/// Bar slot fraction: a finite number in `0..=1` with a positive width.
fn parse_band(value: &str) -> Result<f32, CommandError> {
    value
        .parse::<f32>()
        .ok()
        .filter(|band| band.is_finite() && *band > 0.0 && *band <= 1.0)
        .ok_or_else(|| {
            CommandError::execution(format!(
                "chart: band must be a finite number in 0..=1, got `{value}`"
            ))
        })
}

/// A finite number option.
fn parse_finite_number(command: &str, key: &str, value: &str) -> Result<f64, CommandError> {
    value
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .ok_or_else(|| {
            CommandError::execution(format!(
                "{command}: {key} must be a finite number, got `{value}`"
            ))
        })
}

fn tri_state_label(value: Option<bool>) -> &'static str {
    match value {
        None => "auto",
        Some(true) => "on",
        Some(false) => "off",
    }
}

/// Axis selector for the `axes=` chart option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AxesSelector {
    /// All axes (`x`, `left`, `right`).
    All,
    /// Horizontal X axis.
    X,
    /// Left value axis.
    Left,
    /// Right value axis.
    Right,
    /// Both value axes.
    Y,
}

impl AxesSelector {
    fn from_token(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "all" => Some(Self::All),
            "x" => Some(Self::X),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "y" => Some(Self::Y),
            _ => None,
        }
    }

    const fn token(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::X => "x",
            Self::Left => "left",
            Self::Right => "right",
            Self::Y => "y",
        }
    }

    /// Axes that a `fit` selector targets.
    fn view_axes(self) -> Vec<ViewAxis> {
        match self {
            Self::X => vec![ViewAxis::X],
            Self::Left => vec![ViewAxis::Left],
            Self::Right => vec![ViewAxis::Right],
            Self::Y => vec![ViewAxis::Left, ViewAxis::Right],
            Self::All => vec![ViewAxis::X, ViewAxis::Left, ViewAxis::Right],
        }
    }

    /// Axes that `axis` and `axis-line` apply to.
    fn axis_styles(self, style: &mut ChartStyle) -> Vec<&mut AxisStyle> {
        match self {
            Self::X => vec![&mut style.x],
            Self::Left => vec![&mut style.left],
            Self::Right => vec![&mut style.right],
            Self::Y => vec![&mut style.left, &mut style.right],
            Self::All => vec![&mut style.x, &mut style.left, &mut style.right],
        }
    }

    /// Axes that `grid` applies to.
    ///
    /// The vendor draws one horizontal grid per plane from a single Y axis, so
    /// any Y selector drives both Y sides; `x` touches only the vertical grid.
    fn grid_styles(self, style: &mut ChartStyle) -> Vec<&mut AxisStyle> {
        match self {
            Self::X => vec![&mut style.x],
            Self::Left | Self::Right | Self::Y => vec![&mut style.left, &mut style.right],
            Self::All => vec![&mut style.x, &mut style.left, &mut style.right],
        }
    }
}

/// Parses a comma-separated `axes=` value into selectors.
///
/// Each item is `all`, `x`, `left`, `right` or `y`; duplicates are allowed
/// because applying the same value twice is idempotent.
fn parse_axes_targets(command: &str, value: &str) -> Result<Vec<AxesSelector>, CommandError> {
    let tokens = split_list(value);
    if tokens.is_empty() {
        return Err(CommandError::execution(format!(
            "{command}: axes= needs at least one of all, x, left, right or y"
        )));
    }
    tokens
        .iter()
        .map(|token| {
            AxesSelector::from_token(token).ok_or_else(|| {
                CommandError::execution(format!(
                    "{command}: unknown axes `{token}`; expected all, x, left, right or y"
                ))
            })
        })
        .collect()
}

/// Series target: an exact unique name wins, otherwise a 1-based series number.
fn resolve_series_ref(dataset: &Dataset, reference: &str) -> Result<usize, CommandError> {
    let mut matches = dataset
        .series
        .iter()
        .enumerate()
        .filter(|(_, named)| named.name == reference);
    match (matches.next(), matches.next()) {
        (Some((index, _)), None) => return Ok(index),
        (Some(_), Some(_)) => {
            return Err(CommandError::execution(format!(
                "chart: ambiguous series `{reference}`; use a 1-based series number"
            )));
        }
        (None, _) => {}
    }
    if let Ok(number) = reference.parse::<usize>() {
        if (1..=dataset.series.len()).contains(&number) {
            return Ok(number - 1);
        }
        return Err(CommandError::execution(format!(
            "chart: series number `{reference}` is out of range 1..={}",
            dataset.series.len()
        )));
    }
    Err(CommandError::execution(format!(
        "chart: unknown series `{reference}`; use a name or a 1-based series number"
    )))
}

/// Rejects a log axis whose visible series on the prospective side have
/// non-positive values, naming the first offending series.
///
/// `updates` is the set of pending presentations, so multi-target commands
/// validate the final axis against every series that will share it.
fn validate_log_conflicts(
    dataset: &Dataset,
    updates: &[(usize, Presentation, String)],
) -> Result<(), CommandError> {
    for (_, prospective, _) in updates {
        if !prospective.log {
            continue;
        }
        let side = prospective.y_axis;
        for (index, named) in dataset.series.iter().enumerate() {
            let presentation = updates
                .iter()
                .find(|(target, _, _)| *target == index)
                .map(|(_, pending, _)| pending)
                .unwrap_or(&named.presentation);
            if !presentation.visible || presentation.y_axis != side {
                continue;
            }
            if let Some(bars) = named.series.bars() {
                // OHLC prices span low..high, so every low and high must be
                // positive for a log price axis.
                if bars.low.iter().any(|&low| low <= 0.0)
                    || bars.high.iter().any(|&high| high <= 0.0)
                {
                    return Err(CommandError::execution(format!(
                        "chart: log axis needs positive prices; series `{}` has non-positive lows",
                        named.name
                    )));
                }
            } else if named.series.points().iter().any(|point| point.y <= 0.0) {
                return Err(CommandError::execution(format!(
                    "chart: log axis on the {} side needs positive values; series `{}` has non-positive Y",
                    side.as_str(),
                    named.name
                )));
            }
        }
    }
    Ok(())
}

/// One channel of the `chart color=<up>[,<down>]` update.
#[derive(Debug, Clone, Copy)]
enum ColorUpdate {
    /// Leave the current color untouched.
    Unchanged,
    /// Return to the theme/palette default.
    Clear,
    /// Set an explicit color.
    Set(Color),
}

/// Parses `#up`, `#up,#down`, an empty value (clear both) or an empty side
/// in a pair (leave that side unchanged).
fn parse_color_option(
    command: &str,
    value: &str,
) -> Result<(ColorUpdate, ColorUpdate), CommandError> {
    if value.trim().is_empty() {
        return Ok((ColorUpdate::Clear, ColorUpdate::Clear));
    }
    let parse = |raw: &str| -> Result<ColorUpdate, CommandError> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Ok(ColorUpdate::Unchanged);
        }
        Color::from_token(raw).map(ColorUpdate::Set).ok_or_else(|| {
            CommandError::execution(format!(
                "{command}: unknown color `{raw}`; expected #rrggbb"
            ))
        })
    };

    if !value.contains(',') {
        return Ok((parse(value)?, ColorUpdate::Unchanged));
    }

    let mut parts = value.split(',');
    let up = parts.next().unwrap_or_default();
    let down = parts.next().unwrap_or_default();
    if parts.next().is_some() {
        return Err(CommandError::execution(format!(
            "{command}: color= takes at most two colors (up,down)"
        )));
    }
    Ok((parse(up)?, parse(down)?))
}

/// Parses `[+-]<segment>...` where each segment is `<number><unit>` with
/// unit `s`, `m`, `h`, `d` or `w`, into seconds. Segments may be fractional
/// and combined (`1d5h32m`, `-2h30m`, `1.5h`). A bare number is not a
/// duration so callers can fall back to seconds.
fn parse_duration(raw: &str) -> Option<f64> {
    let (sign, body) = match raw.as_bytes().first().copied()? {
        b'+' => (1.0, &raw[1..]),
        b'-' => (-1.0, &raw[1..]),
        _ => (1.0, raw),
    };
    if body.is_empty() {
        return None;
    }
    let mut total = 0.0;
    let mut rest = body;
    while !rest.is_empty() {
        let number_end = rest
            .find(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
            .unwrap_or(rest.len());
        if number_end == 0 {
            return None;
        }
        let number = rest[..number_end].parse::<f64>().ok()?;
        if !number.is_finite() {
            return None;
        }
        rest = &rest[number_end..];
        let unit = rest.chars().next()?;
        let scale = match unit.to_ascii_lowercase() {
            's' => 1.0,
            'm' => 60.0,
            'h' => 3_600.0,
            'd' => 86_400.0,
            'w' => 604_800.0,
            _ => return None,
        };
        total += number * scale;
        rest = &rest[unit.len_utf8()..];
    }
    Some(sign * total)
}

fn parse_option_char(key: &str, value: &str) -> Result<Option<char>, CommandError> {
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (None, _) => Ok(None),
        (Some(ch), None) => Ok(Some(ch)),
        _ => Err(CommandError::execution(format!(
            "open: {key} must be one character, got `{value}`"
        ))),
    }
}

fn required_arg<'a>(
    command: &'a Command,
    index: usize,
    what: &str,
) -> Result<&'a str, CommandError> {
    command
        .positional
        .get(index)
        .map(String::as_str)
        .ok_or_else(|| CommandError::execution(format!("{}: missing {what}", command.name)))
}

fn number_arg(command: &Command, index: usize, what: &str) -> Result<f64, CommandError> {
    let raw = required_arg(command, index, what)?;
    let value = raw.parse::<f64>().map_err(|_| {
        CommandError::execution(format!("{}: invalid {what} `{raw}`", command.name))
    })?;
    if !value.is_finite() {
        return Err(CommandError::execution(format!(
            "{}: {what} must be finite",
            command.name
        )));
    }
    Ok(value)
}

fn label_option(command: &Command) -> Option<String> {
    command.options.get("label").cloned()
}

/// Rejects any option key not in `allowed`.
fn ensure_options(command: &Command, allowed: &[&str]) -> Result<(), CommandError> {
    for key in command.options.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(CommandError::execution(format!(
                "{}: unknown option `{key}`",
                command.name
            )));
        }
    }
    Ok(())
}

/// Parses the optional `axis=` option into exactly one axis.
fn axis_option(command: &Command) -> Result<Option<ViewAxis>, CommandError> {
    command
        .options
        .get("axis")
        .map(|value| parse_single_axis(&command.name, value))
        .transpose()
}

/// Left value axis is not rendered on OHLC datasets, so it cannot be targeted.
fn ohlc_left_axis_error(command: &str) -> CommandError {
    CommandError::execution(format!(
        "{command}: the left value axis is not available on OHLC datasets; use axis=right"
    ))
}

/// One axis id: `x`, `left` or `right`; a comma list is rejected.
fn parse_single_axis(command: &str, value: &str) -> Result<ViewAxis, CommandError> {
    if value.contains(',') {
        return Err(CommandError::execution(format!(
            "{command}: axis= takes exactly one axis, got `{value}`"
        )));
    }
    ViewAxis::from_token(value).ok_or_else(|| {
        CommandError::execution(format!(
            "{command}: unknown axis `{value}`; expected x, left or right"
        ))
    })
}

/// Breathing room from the data bounds to the plot edges, per side.
const FIT_PADDING: f64 = 0.03;

/// Dataset display name from the opened path.
fn dataset_name(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Expands a degenerate range and adds breathing room, per axis.
fn fit_range(range: (f64, f64)) -> (f64, f64) {
    let (mut min, mut max) = range;
    if min == max {
        min -= 0.5;
        max += 0.5;
    }
    let pad = (max - min) * FIT_PADDING;
    (min - pad, max + pad)
}

/// Expands a degenerate data range and adds breathing room on all four sides.
fn fitted(range: Viewport) -> Viewport {
    let (x_min, x_max) = fit_range((range.x_min, range.x_max));
    let (y_min, y_max) = fit_range((range.y_min, range.y_max));
    Viewport {
        x_min,
        x_max,
        y_min,
        y_max,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AxisStyle, ChartStyle, Point, Series};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn fixture(name: &str) -> PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    fn open_command(path: &std::path::Path) -> String {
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
        state.execute(&open_command(&path))?;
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
        state.execute(&open_command(&fixture("simple.csv")))?;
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
            "# header\n\n{}\nvline 42 label=\"Breakout\"\nquit\nstatus\n",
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
    fn viewport_commands_update_bounds() -> TestResult {
        let mut state = CoreState::new();
        let output = state.execute("range 10 20")?;
        assert!(output.effects.viewport_dirty);
        assert_eq!(state.viewport().x_min, 10.0);
        assert_eq!(state.viewport().x_max, 20.0);

        state.execute("zoom 2")?;
        assert!((state.viewport().x_min - 12.5).abs() < 1e-9);
        assert!((state.viewport().x_max - 17.5).abs() < 1e-9);

        state.execute("pan 5 -3")?;
        assert!((state.viewport().x_min - 17.5).abs() < 1e-9);
        assert!((state.viewport().x_max - 22.5).abs() < 1e-9);
        assert_eq!(state.viewport().y_min, -3.0);
        assert_eq!(state.viewport().y_max, -2.0);
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);
        assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);

        state.execute("fit")?;
        assert_eq!(state.viewport(), Viewport::default());
        assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Auto);
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);
        Ok(())
    }

    #[test]
    fn fit_fits_the_drawn_presentation() -> TestResult {
        let mut bars = open_chart_dataset("fit-bars", "x,a\n0,10\n1,20\n", "a")?;
        bars.execute("chart mark=bars base=100")?;
        let expected = bars
            .data()
            .and_then(Dataset::display_bounds)
            .ok_or("bars bounds")?;
        assert_eq!((expected.y_min, expected.y_max), (10.0, 100.0));
        bars.execute("fit")?;
        assert_eq!(bars.viewport(), fitted(expected));

        let mut stacked = open_chart_dataset("fit-stack", "x,a,b\n0,10,5\n1,20,15\n", "a,b")?;
        stacked.execute("chart series=1,2 mark=bars stack=total")?;
        let expected = stacked
            .data()
            .and_then(Dataset::display_bounds)
            .ok_or("stack bounds")?;
        assert_eq!((expected.y_min, expected.y_max), (0.0, 35.0));
        stacked.execute("fit")?;
        assert_eq!(stacked.viewport(), fitted(expected));
        Ok(())
    }

    #[test]
    fn fit_ignores_hidden_series() -> TestResult {
        let mut state = open_chart_dataset("fit-hidden", "x,a,b\n0,1,-1000\n1,2,1000\n", "a,b")?;
        state.execute("chart series=b visible=false")?;
        let expected = state
            .data()
            .and_then(Dataset::display_bounds)
            .ok_or("bounds")?;
        assert_eq!((expected.y_min, expected.y_max), (1.0, 2.0));
        state.execute("fit")?;
        assert_eq!(state.viewport(), fitted(expected));
        Ok(())
    }

    #[test]
    fn fit_axes_selector_marks_only_listed_axes_auto() -> TestResult {
        let mut state = open_chart_dataset("fit-selector", "x,a,b\n0,1,10\n1,2,20\n", "a,b")?;
        state.execute("range 1 2")?;
        state.execute("range 100 200 axis=left")?;
        state.execute("range 300 400 axis=right")?;
        assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Manual);
        assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Manual);
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);

        let output = state.execute("fit axes=left,right")?;
        assert!(output.effects.viewport_dirty);
        assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Manual);
        assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);
        assert!((state.axis_view(ViewAxis::Right).min - 0.43).abs() < 1e-9);
        assert!((state.axis_view(ViewAxis::Right).max - 20.57).abs() < 1e-9);

        state.execute("fit")?;
        assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Auto);
        assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);
        Ok(())
    }

    #[test]
    fn range_zoom_and_pan_switch_only_the_target_axis_to_manual() -> TestResult {
        let mut state = CoreState::new();
        state.execute("range 0 10 axis=right")?;
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);
        assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Auto);
        assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);

        state.execute("zoom 2 axis=left")?;
        assert!((state.axis_view(ViewAxis::Left).min - 0.25).abs() < 1e-9);
        assert!((state.axis_view(ViewAxis::Left).max - 0.75).abs() < 1e-9);
        assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Manual);
        // The earlier manual right range is untouched.
        assert_eq!(state.axis_view(ViewAxis::Right).min, 0.0);
        assert_eq!(state.axis_view(ViewAxis::Right).max, 10.0);

        state.execute("range 4 8")?;
        assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Manual);
        Ok(())
    }

    #[test]
    fn view_switches_one_mode_without_changing_the_range() -> TestResult {
        let mut state = CoreState::new();
        state.execute("range 2 8")?;
        let output = state.execute("view axis=x mode=auto")?;
        assert!(output.effects.viewport_dirty);
        let view = state.axis_view(ViewAxis::X);
        assert_eq!(view.mode, ViewMode::Auto);
        assert_eq!((view.min, view.max), (2.0, 8.0));

        state.execute("view axis=x mode=manual")?;
        let view = state.axis_view(ViewAxis::X);
        assert_eq!(view.mode, ViewMode::Manual);
        assert_eq!((view.min, view.max), (2.0, 8.0));
        assert!(state.execute("view axis=x").is_err());
        assert!(state.execute("view axis=x mode=sideways").is_err());
        Ok(())
    }

    #[test]
    fn pan_x_does_not_change_a_y_mode() -> TestResult {
        let mut state = CoreState::new();
        state.execute("pan 5")?;
        assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Manual);
        assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);

        state.execute("pan 5 2 axis=left")?;
        assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Manual);
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);
        Ok(())
    }

    #[test]
    fn axis_selectors_validate_arity_and_names() -> TestResult {
        let mut state = open_chart_dataset("axis-arity", "x,a\n0,1\n1,2\n", "a")?;
        assert!(state.execute("fit axes=left,right").is_ok());
        assert!(state.execute("range 0 10 axis=right").is_ok());
        assert!(state.execute("zoom 2 axis=left").is_ok());
        assert!(state.execute("pan 1 2 axis=left").is_ok());

        // Either `axis=` or `axes=`, never both.
        assert!(state.execute("fit axis=x axes=left").is_err());
        assert!(state.execute("range 0 1 axis=x axes=left").is_err());
        // Unknown axes are rejected by every selector.
        assert!(state.execute("range 0 1 axis=top").is_err());
        assert!(state.execute("fit axes=top").is_err());
        assert!(state.execute("view axis=bottom mode=auto").is_err());
        // `axis=` is a single id, never a comma list.
        assert!(state.execute("zoom 2 axis=left,right").is_err());
        // A pan with `axis=` needs a `dy`.
        assert!(state.execute("pan 1 axis=right").is_err());
        assert!(state.execute("pan 1 2 axis=x").is_err());
        Ok(())
    }

    #[test]
    fn annotation_axis_selects_the_value_axis() -> TestResult {
        let mut state = CoreState::new();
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
        Ok(())
    }

    #[test]
    fn status_reports_per_axis_modes() -> TestResult {
        let mut state = CoreState::new();
        state.execute("range 1 2")?;
        let output = state.execute("status")?;
        assert!(output.message.contains("view: x manual"));
        assert!(output.message.contains("left auto"));
        assert!(output.message.contains("right auto"));
        Ok(())
    }

    #[test]
    fn annotations_add_and_clear() -> TestResult {
        let mut state = CoreState::new();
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
        let output = state.execute("clear-annotations")?;
        assert!(output.effects.annotations_dirty);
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
    fn x_commands_accept_iso8601_on_a_timestamp_domain() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&open_command(&fixture("timestamp.csv")))?;

        let output = state.execute("range 2024-01-02 2024-01-03")?;
        assert!(
            output.message.contains("2024-01-02T00:00:00Z"),
            "{}",
            output.message
        );
        let x = state.axis_view(ViewAxis::X);
        assert_eq!(x.mode, ViewMode::Manual);
        assert_eq!((x.min, x.max), (1_704_153_600.0, 1_704_240_000.0));

        state.execute("range 2024-01-02T00:00:00 2024-01-03T00:00:00")?;
        let x = state.axis_view(ViewAxis::X);
        assert_eq!((x.min, x.max), (1_704_153_600.0, 1_704_240_000.0));

        state.execute(r#"range "2024-01-02 03:04:05" "2024-01-03 03:04:05""#)?;
        let x = state.axis_view(ViewAxis::X);
        assert_eq!((x.min, x.max), (1_704_164_645.0, 1_704_251_045.0));

        // Pan accepts a duration on a timestamp X axis and reports it as one.
        state.execute("range 2024-01-02 2024-01-03")?;
        let output = state.execute("pan 1h")?;
        assert!(output.message.contains("dx=1h"), "{}", output.message);
        assert_eq!(state.axis_view(ViewAxis::X).min, 1_704_157_200.0);
        state.execute("pan 30m")?;
        assert_eq!(state.axis_view(ViewAxis::X).min, 1_704_159_000.0);
        let output = state.execute("pan -1d")?;
        assert!(output.message.contains("dx=-1d"), "{}", output.message);
        let x = state.axis_view(ViewAxis::X);
        assert_eq!((x.min, x.max), (1_704_072_600.0, 1_704_159_000.0));

        // A plain number is still seconds.
        state.execute("range 2024-01-02 2024-01-03")?;
        state.execute("pan 60")?;
        assert_eq!(state.axis_view(ViewAxis::X).min, 1_704_153_660.0);

        state.execute("vline 2024-01-02")?;
        state.execute("zone 2024-01-02 2024-01-03")?;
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
        assert!(
            output.message.contains("2024-01-02T00:00:00Z"),
            "{}",
            output.message
        );
        Ok(())
    }

    #[test]
    fn pan_accepts_composite_durations_on_a_timestamp_axis() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&open_command(&fixture("timestamp.csv")))?;
        for (delta, seconds) in [
            ("1d5h32m", 106_320.0),
            ("1d5m", 86_700.0),
            ("-2h30m", -9_000.0),
        ] {
            state.execute("range 2024-01-02 2024-01-03")?;
            let output = state.execute(&format!("pan {delta}"))?;
            assert!(
                output.message.contains(&format!("dx={delta}")),
                "`{delta}`: {}",
                output.message
            );
            assert_eq!(state.axis_view(ViewAxis::X).min, 1_704_153_600.0 + seconds);
        }
        Ok(())
    }

    #[test]
    fn pan_rejects_a_duration_on_a_numeric_axis() -> TestResult {
        let mut state = open_chart_dataset("pan-numeric", "x,a\n0,1\n1,2\n", "a")?;
        state.execute("range 0 10")?;

        let error = state.execute("pan 1h").unwrap_err();
        assert_eq!(
            error.to_string(),
            "pan: invalid <dx> `1h`; expected a number"
        );

        // `range` uses the same numeric-coordinate rule.
        let error = state.execute("range 1h 2h").unwrap_err();
        assert_eq!(
            error.to_string(),
            "range: invalid <min> `1h`; expected a number"
        );
        Ok(())
    }

    #[test]
    fn range_on_y_still_requires_numbers() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&open_command(&fixture("timestamp.csv")))?;
        let before = state.view;

        let error = state
            .execute("range 2024-01-02 2024-01-03 axis=right")
            .unwrap_err();
        assert!(error.to_string().contains("invalid <min>"), "{}", error);
        assert_eq!(state.view, before);
        Ok(())
    }

    #[test]
    fn data_generation_changes_only_on_a_new_dataset() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&open_command(&fixture("simple.csv")))?;
        let opened = state.data_generation();
        assert_eq!(opened, 1);

        state.execute("range 0 1")?;
        state.execute("zoom 2")?;
        state.execute("vline 1")?;
        assert_eq!(state.data_generation(), opened);

        state.execute(&open_command(&fixture("timestamp.csv")))?;
        assert_eq!(state.data_generation(), opened + 1);
        Ok(())
    }

    #[test]
    fn viewport_revision_tracks_desired_viewport_only() -> TestResult {
        let mut state = CoreState::new();
        assert_eq!(state.viewport_revision(), 0);

        state.execute(&open_command(&fixture("simple.csv")))?;
        assert_eq!(state.viewport_revision(), 1);

        state.execute("vline 1")?;
        state.execute("status")?;
        assert_eq!(state.viewport_revision(), 1);

        state.execute("range 0 1")?;
        assert_eq!(state.viewport_revision(), 2);
        state.execute("zoom 2")?;
        assert_eq!(state.viewport_revision(), 3);
        state.execute("pan 1")?;
        assert_eq!(state.viewport_revision(), 4);
        state.execute("fit")?;
        assert_eq!(state.viewport_revision(), 5);

        let generation = state.generation();
        let live = Viewport {
            x_min: 11.0,
            x_max: 22.0,
            y_min: -1.0,
            y_max: 1.0,
        };
        state.record_engine_viewport(live);
        assert_eq!(state.viewport(), live);
        assert_eq!(state.viewport_revision(), 5);
        assert_eq!(state.generation(), generation);
        Ok(())
    }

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
        assert!(
            matches!(error, Err(CommandError::Execution(message)) if message.contains("line 3"))
        );
        assert!(state.dataset_path().is_none());
    }

    #[test]
    fn category_axis_anchors_store_the_key() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&open_command(&fixture("categories.csv")))?;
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
    fn categorical_viewport_covers_the_last_slot() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&open_command(&fixture("categories.csv")))?;
        assert_eq!(
            state.data_range(),
            Some(Viewport {
                x_min: 0.0,
                x_max: 2.0,
                y_min: 10.0,
                y_max: 20.0,
            })
        );
        // The last category center is 1.5; the view must reach past it.
        assert!(state.viewport().x_min < 0.0);
        assert!(state.viewport().x_max > 1.5);
        Ok(())
    }

    #[test]
    fn annotations_generation_tracks_annotation_changes() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&open_command(&fixture("simple.csv")))?;
        let opened = state.annotations_generation();

        state.execute("vline 1")?;
        assert_eq!(state.annotations_generation(), opened + 1);
        state.execute("range 0 1")?;
        assert_eq!(state.annotations_generation(), opened + 1);
        state.execute("clear-annotations")?;
        assert_eq!(state.annotations_generation(), opened + 2);
        Ok(())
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
        let path =
            std::env::temp_dir().join(format!("vvv-load-{}-{}.vvv", std::process::id(), "load"));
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
    fn status_returns_structured_payload() -> TestResult {
        let mut state = CoreState::new();
        let path = fixture("simple.csv");
        state.execute(&open_command(&path))?;
        state.execute("vline 1")?;
        let output = state.execute("status")?;
        let Some(Payload::Status(report)) = output.payload else {
            return Err("missing status payload".into());
        };
        assert_eq!(report.points, 3);
        assert_eq!(report.series, ["values"]);
        assert_eq!(report.axis, Some(AxisKind::ContinuousNumeric));
        assert_eq!(report.annotations, 1);
        assert_eq!(report.dataset.as_deref(), Some(path.as_path()));
        assert_eq!(
            report.data_range,
            Some(Viewport {
                x_min: 0.0,
                x_max: 2.0,
                y_min: 1.0,
                y_max: 5.0,
            })
        );
        assert!(output.message.contains("points: 3"));
        assert!(output.message.contains("axis: continuous-numeric"));
        assert!(output.message.contains("data: x [0, 2] y [1, 5]"));
        assert!(output.message.contains("viewport: x ["));
        let position = |needle: &str| output.message.find(needle).unwrap_or(usize::MAX);
        assert!(position("dataset:") < position("axis:"));
        assert!(position("axis:") < position("data:"));
        assert!(position("data:") < position("points:"));
        assert!(position("points:") < position("annotations:"));
        assert!(position("annotations:") < position("viewport:"));
        Ok(())
    }

    #[test]
    fn help_lists_catalog_and_single_command() -> TestResult {
        let mut state = CoreState::new();
        let output = state.execute("help")?;
        let Some(Payload::Help(report)) = output.payload else {
            return Err("missing help payload".into());
        };
        assert_eq!(report.commands.len(), CATALOG.len());

        let output = state.execute("help zoom")?;
        let Some(Payload::Help(report)) = output.payload else {
            return Err("missing help payload".into());
        };
        assert_eq!(report.commands.len(), 1);
        assert_eq!(report.commands[0].name, "zoom");
        Ok(())
    }

    #[test]
    fn help_groups_commands_and_aligns_descriptions() -> TestResult {
        let mut state = CoreState::new();
        let output = state.execute("help")?;
        assert_eq!(output.message.lines().next(), Some("Data & Session"));
        assert!(output.message.contains("\n\nViewport & Navigation\n"));
        assert!(output.message.contains("\n  open <path>"));
        assert!(!output.message.contains("[Data & Session]"));

        let range = output
            .message
            .lines()
            .find(|line| line.trim_start().starts_with("range <min>"))
            .ok_or("missing range row")?;
        let zoom = output
            .message
            .lines()
            .find(|line| line.trim_start().starts_with("zoom <factor>"))
            .ok_or("missing zoom row")?;
        assert_eq!(range.find("Set the visible"), zoom.find("Zoom one axis"));

        let output = state.execute("help zoom")?;
        assert!(
            output
                .message
                .starts_with("zoom <factor> [axis=<id>]\n  Zoom one axis")
        );
        assert!(output.message.contains("aliases: z"));
        assert!(output.message.contains("category: Viewport & Navigation"));
        Ok(())
    }

    #[test]
    fn help_open_lists_parsing_options() -> TestResult {
        let mut state = CoreState::new();
        let output = state.execute("help open")?;
        for key in [
            "profile=<name>",
            "delimiter=<char>",
            "comment=<char>",
            "trim=<bool>",
            "header=<bool>",
            "datetime-column=<col>",
            "datetime-format=<template>",
            "zone=<zone>",
            "epoch=<s|ms>",
            "x=<col>",
            "x-kind=<kind>",
            "y=<cols>",
            "ohlc=<cols>",
            "volume=<col>",
            "exclude=<cols>",
            "number-locale=<locale>",
            "on-error=<abort|ignore>",
        ] {
            assert!(
                output.message.contains(key),
                "help open missing `{key}`:\n{}",
                output.message
            );
        }
        Ok(())
    }

    #[test]
    fn help_table_lists_table_options() -> TestResult {
        let mut state = CoreState::new();
        let output = state.execute("help table")?;
        for key in [
            "numbers=<bool>",
            "pad=<n>",
            "hide=<columns>",
            "search=<text>",
        ] {
            assert!(
                output.message.contains(key),
                "help table missing `{key}`:\n{}",
                output.message
            );
        }
        Ok(())
    }

    #[test]
    fn help_catalog_keeps_options_out_of_the_table() -> TestResult {
        let mut state = CoreState::new();
        let catalog = state.execute("help")?;
        let open_row = catalog
            .message
            .lines()
            .find(|line| line.trim_start().starts_with("open <path>"))
            .ok_or("missing open row")?;
        assert!(open_row.contains("Load a local CSV dataset"));
        assert!(
            !open_row.contains("datetime-column"),
            "options belong to `help open`, not the catalog: {open_row}"
        );

        let detail = state.execute("help open")?;
        assert!(detail.message.contains("datetime-column=<col>"));
        Ok(())
    }

    #[test]
    fn invalid_arguments_are_reported() {
        let mut state = CoreState::new();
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
        assert!(matches!(
            state.execute("save"),
            Err(CommandError::Execution(_))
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
    fn table_command_toggles_the_table_panel() -> TestResult {
        let mut state = CoreState::new();
        assert!(!state.show_table());
        assert!(state.row_numbers(), "row numbers default on");
        let shown = state.execute("table")?;
        assert!(state.show_table());
        assert_eq!(shown.message, "table shown");
        let hidden = state.execute("table")?;
        assert!(!state.show_table());
        assert_eq!(hidden.message, "table hidden");

        let numbers = state.execute("table numbers=true")?;
        assert!(state.show_table());
        assert!(state.row_numbers());
        assert_eq!(numbers.message, "row numbers on");
        assert_eq!(state.table_pad(), 2, "default column gap");
        let plain = state.execute("table numbers=no")?;
        assert!(!state.row_numbers());
        assert!(state.show_table());
        assert_eq!(plain.message, "row numbers off");

        let gap = state.execute("table pad=3")?;
        assert_eq!(state.table_pad(), 3);
        assert!(state.show_table());
        assert_eq!(gap.message, "column gap 3");

        let both = state.execute("table numbers=1 pad=4")?;
        assert!(state.row_numbers());
        assert_eq!(state.table_pad(), 4);
        assert!(state.show_table());
        assert_eq!(both.message, "row numbers on, column gap 4");
        Ok(())
    }

    #[test]
    fn table_command_hides_columns_by_name_and_index() -> TestResult {
        let mut state = CoreState::new();
        assert!(
            state.execute("table hide=x").is_err(),
            "the hidden set needs a dataset"
        );
        state.execute(&open_command(&fixture("simple.csv")))?;

        let by_name = state.execute("table hide=y")?;
        assert!(state.show_table());
        assert_eq!(by_name.message, "hidden y");
        assert_eq!(state.table_columns().visible(), [true, false]);

        let by_index = state.execute("table hide=1")?;
        assert_eq!(by_index.message, "hidden x");
        assert_eq!(
            state.table_columns().visible(),
            [false, true],
            "a new hide= value replaces the hidden set"
        );

        let both = state.execute("table hide=1,y")?;
        assert_eq!(both.message, "hidden x,y");
        assert_eq!(state.table_columns().visible(), [false, false]);

        let cleared = state.execute("table hide=")?;
        assert_eq!(cleared.message, "all columns visible");
        assert_eq!(state.table_columns().visible(), [true, true]);
        Ok(())
    }

    #[test]
    fn table_hide_rejects_unknown_columns_and_indices() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&open_command(&fixture("simple.csv")))?;
        for (line, needle) in [
            ("table hide=z", "unknown column `z`"),
            ("table hide=#x", "unknown column `#x`"),
            ("table hide=0", "out of range 1..=2"),
            ("table hide=3", "out of range 1..=2"),
        ] {
            let error = state.execute(line).expect_err(line);
            assert!(
                matches!(&error, CommandError::Execution(message) if message.contains(needle)),
                "{line}: {error}"
            );
        }
        assert_eq!(
            state.table_columns().visible(),
            [true, true],
            "invalid values change nothing"
        );
        Ok(())
    }

    #[test]
    fn table_hide_accepts_a_literal_hash_name() -> TestResult {
        let dataset = temp_file("hash-name", "csv");
        std::fs::write(&dataset, "x,#1\n1,2\n3,4\n")?;
        let mut state = CoreState::new();
        state.execute(&open_command(&dataset))?;

        let output = state.execute("table hide=#1")?;
        assert_eq!(output.message, "hidden #1");
        assert_eq!(state.table_columns().visible(), [true, false]);

        let _ = std::fs::remove_file(&dataset);
        Ok(())
    }

    #[test]
    fn table_hide_rejects_ambiguous_duplicate_names() -> TestResult {
        let dataset = temp_file("duplicate-names", "csv");
        std::fs::write(&dataset, "a,col,col\n1,2,3\n")?;
        let mut state = CoreState::new();
        state.execute(&open_command(&dataset))?;

        let error = state
            .execute("table hide=col")
            .expect_err("a shared name is ambiguous");
        assert!(
            matches!(&error, CommandError::Execution(message)
                if message.contains("ambiguous column `col`")),
            "{error}"
        );

        let hidden = state.execute("table hide=2")?;
        assert_eq!(hidden.message, "hidden col");
        assert_eq!(state.table_columns().visible(), [true, false, true]);

        let _ = std::fs::remove_file(&dataset);
        Ok(())
    }

    #[test]
    fn open_resolves_column_refs_by_name_or_one_based_index() -> TestResult {
        let dataset = temp_file("column-refs", "csv");
        std::fs::write(&dataset, "date,a,b\n1,10,100\n2,20,200\n")?;
        let path = quote(&dataset.to_string_lossy());
        let mut state = CoreState::new();

        state.execute(&format!("open {path} x=1 y=3"))?;
        assert_eq!(state.series_count(), 1);
        assert_eq!(
            state
                .data()
                .map(|data| data.series_names().collect::<Vec<_>>()),
            Some(vec!["b"])
        );

        state.execute(&format!("open {path} x=date y=a,b"))?;
        assert_eq!(state.series_count(), 2);

        for (options, needle) in [
            ("x=1 y=0", "out of range 1..=3"),
            ("x=1 y=9", "out of range 1..=3"),
            ("x=1 y=missing", "unknown column `missing`"),
            ("x=1 y=1", "same column"),
            ("x=1 y=2,2", "duplicate y column"),
        ] {
            let error = state
                .execute(&format!("open {path} {options}"))
                .expect_err(options);
            assert!(
                matches!(&error, CommandError::Execution(message) if message.contains(needle)),
                "{options}: {error}"
            );
        }

        let _ = std::fs::remove_file(&dataset);
        Ok(())
    }

    #[test]
    fn table_search_sets_and_clears_the_query() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&open_command(&fixture("simple.csv")))?;
        assert_eq!(state.table_search(), "");

        let set = state.execute("table search=open")?;
        assert!(state.show_table());
        assert_eq!(set.message, "search `open`");
        assert_eq!(state.table_search(), "open");

        let words = state.execute("table search=\"open high\"")?;
        assert_eq!(words.message, "search `open high`");
        assert_eq!(state.table_search(), "open high");

        let cleared = state.execute("table search=")?;
        assert_eq!(cleared.message, "search cleared");
        assert_eq!(state.table_search(), "");
        assert!(state.show_table());
        Ok(())
    }

    #[test]
    fn table_search_is_independent_of_column_visibility() -> TestResult {
        let mut state = CoreState::new();
        state.execute(&open_command(&fixture("simple.csv")))?;

        state.execute("table hide=y")?;
        assert_eq!(state.table_search(), "");

        state.execute("table search=hello")?;
        assert_eq!(state.table_columns().visible(), [true, false]);

        state.execute("table hide=1")?;
        assert_eq!(state.table_search(), "hello");
        assert_eq!(state.table_columns().visible(), [false, true]);
        Ok(())
    }

    #[test]
    fn open_clears_the_table_search() -> TestResult {
        let mut state = CoreState::new();
        let path = open_command(&fixture("simple.csv"));
        state.execute(&path)?;
        state.execute("table search=hello")?;
        state.execute(&path)?;
        assert_eq!(state.table_search(), "");
        Ok(())
    }

    #[test]
    fn table_command_rejects_legacy_forms_and_bad_values() {
        let mut state = CoreState::new();
        for line in ["table numbers", "table pad 2", "table numbers pad 2"] {
            let error = state
                .execute(line)
                .expect_err("positional options must be rejected");
            assert!(
                matches!(&error, CommandError::Execution(message)
                    if message.contains("unexpected argument(s)")
                        && message.contains("numbers=true")),
                "{line}: {error}"
            );
        }
        assert!(!state.show_table(), "rejected lines change nothing");
        assert!(state.row_numbers(), "row numbers are on by default");

        for line in ["table pad=0", "table pad=1.5", "table pad=x"] {
            let error = state
                .execute(line)
                .expect_err("invalid pad values must be rejected");
            assert!(
                matches!(&error, CommandError::Execution(message)
                    if message.contains("pad must be a whole number >= 1")),
                "{line}: {error}"
            );
        }
        assert!(!state.show_table(), "invalid values show no table");

        let unknown = state
            .execute("table bogus=1")
            .expect_err("unknown options must be rejected");
        assert!(
            matches!(&unknown, CommandError::Execution(message)
                if message.contains("unknown option `bogus`")
                    && message.contains("numbers=true")),
            "{unknown}"
        );

        let bad_bool = state
            .execute("table numbers=maybe")
            .expect_err("invalid booleans must be rejected");
        assert!(
            matches!(&bad_bool, CommandError::Execution(message)
                if message.contains("numbers must be true or false")),
            "{bad_bool}"
        );

        assert!(state.execute("table numbers=true pad=0").is_err());
        assert!(
            state.row_numbers(),
            "options are validated before any state changes"
        );
    }

    #[test]
    fn script_error_reports_line_number() {
        let mut state = CoreState::new();
        let script = format!("# c\n{}\nbogus\n", open_command(&fixture("simple.csv")));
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
    }

    fn temp_file(name: &str, extension: &str) -> PathBuf {
        std::env::temp_dir().join(format!("vvv-{name}-{}.{extension}", std::process::id()))
    }

    fn open_chart_dataset(
        name: &str,
        body: &str,
        y: &str,
    ) -> Result<CoreState, Box<dyn std::error::Error>> {
        let dataset = temp_file(name, "csv");
        std::fs::write(&dataset, body)?;
        let mut state = CoreState::new();
        state.execute(&format!(
            "open {} x=x y={y}",
            quote(&dataset.to_string_lossy())
        ))?;
        let _ = std::fs::remove_file(&dataset);
        Ok(state)
    }

    fn series_presentation(state: &CoreState, index: usize) -> &Presentation {
        state
            .data()
            .and_then(|data| data.series.get(index))
            .map(|named| &named.presentation)
            .expect("missing series presentation")
    }

    /// A [`ChartStyle`] with the same axis chrome on `x`, `left` and `right`.
    fn all_axes(
        visible: Option<bool>,
        line_visible: Option<bool>,
        grid: Option<bool>,
    ) -> ChartStyle {
        let side = AxisStyle {
            visible,
            line_visible,
            grid,
        };
        ChartStyle {
            x: side,
            left: side,
            right: side,
            ..ChartStyle::default()
        }
    }

    #[test]
    fn chart_command_sets_tristate_chart_keys() -> TestResult {
        let mut state = CoreState::new();
        let output = state.execute("chart axis=false axis-line=auto grid=1")?;
        assert!(output.message.contains("axis off"));
        assert!(output.message.contains("grid on"));
        assert_eq!(state.chart_style(), all_axes(Some(false), None, Some(true)));
        assert_eq!(state.presentation_revision(), 1);

        state.execute("chart axis=yes axis-line=0 grid=auto")?;
        assert_eq!(state.chart_style(), all_axes(Some(true), Some(false), None));
        assert_eq!(state.presentation_revision(), 2);
        Ok(())
    }

    #[test]
    fn chart_command_addresses_series_by_name_and_index() -> TestResult {
        let mut state = open_chart_dataset("chart-address", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
        state.execute("chart series=a mark=bars")?;
        assert_eq!(series_presentation(&state, 0).mark, MarkKind::Bars);
        assert_eq!(series_presentation(&state, 1).mark, MarkKind::Line);

        state.execute("chart series=2 line-style=dashed")?;
        assert_eq!(series_presentation(&state, 1).line_style, LineStyle::Dashed);
        Ok(())
    }

    #[test]
    fn chart_command_selects_area_mark() -> TestResult {
        let mut state = open_chart_dataset("chart-area", "x,a\n1,10\n2,20\n", "a")?;
        state.execute("chart mark=area")?;
        assert_eq!(series_presentation(&state, 0).mark, MarkKind::Area);
        Ok(())
    }

    #[test]
    fn chart_marker_size_applies_to_scatter_only() -> TestResult {
        let mut state = open_chart_dataset("chart-marker-size", "x,a\n1,10\n2,20\n", "a")?;
        let output = state.execute("chart mark=scatter marker-size=7")?;
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.mark, MarkKind::Scatter);
        assert_eq!(presentation.marker_size, Some(7.0));
        assert!(
            output.message.contains("marker-size 7"),
            "{}",
            output.message
        );

        state.execute("chart mark=line")?;
        let before = series_presentation(&state, 0).clone();
        let error = state.execute("chart marker-size=5").unwrap_err();
        assert_eq!(
            error.to_string(),
            "chart: marker-size is only applicable to scatter marks"
        );
        assert_eq!(series_presentation(&state, 0), &before);
        Ok(())
    }

    #[test]
    fn chart_line_width_is_rejected_on_scatter() -> TestResult {
        let mut state = open_chart_dataset("chart-line-width-scatter", "x,a\n1,10\n2,20\n", "a")?;
        state.execute("chart mark=scatter")?;
        let before = series_presentation(&state, 0).clone();
        let error = state.execute("chart line-width=3").unwrap_err();
        assert_eq!(
            error.to_string(),
            "chart: line-width is not applicable to scatter marks; use marker-size"
        );
        assert_eq!(series_presentation(&state, 0), &before);

        // Switching to scatter and setting line-width in one command also fails.
        let error = state
            .execute("chart mark=scatter line-width=3")
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "chart: line-width is not applicable to scatter marks; use marker-size"
        );
        Ok(())
    }

    #[test]
    fn chart_marker_size_validates_every_target_before_mutating() -> TestResult {
        let mut state = open_chart_dataset(
            "chart-marker-size-atomic",
            "x,a,b\n1,10,100\n2,20,200\n",
            "a,b",
        )?;
        state.execute("chart series=a mark=scatter")?;
        let before = series_presentation(&state, 0).clone();
        // `a` is scatter but `b` is still a line, so the whole command fails.
        let error = state.execute("chart series=a,b marker-size=7").unwrap_err();
        assert_eq!(
            error.to_string(),
            "chart: marker-size is only applicable to scatter marks"
        );
        assert_eq!(series_presentation(&state, 0), &before);
        assert_eq!(series_presentation(&state, 1).marker_size, None);
        Ok(())
    }

    #[test]
    fn chart_command_reports_inactive_stack_for_line_and_scatter() -> TestResult {
        let mut state =
            open_chart_dataset("chart-stack-note", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;

        let output = state.execute("chart series=a stack=total")?;
        assert!(
            output
                .message
                .contains("stack total (inactive until mark=bars|area)"),
            "{}",
            output.message
        );
        assert_eq!(
            series_presentation(&state, 0).stack.as_deref(),
            Some("total")
        );

        // The same key on a stacking mark has no warning.
        state.execute("chart series=a mark=bars")?;
        let output = state.execute("chart series=a stack=total")?;
        assert!(!output.message.contains("inactive"), "{}", output.message);

        // Clearing the stack never warns.
        let output = state.execute("chart series=b stack=total")?;
        assert!(output.message.contains("inactive"));
        let output = state.execute("chart series=b stack=")?;
        assert!(output.message.contains("stack cleared"));
        assert_eq!(series_presentation(&state, 1).stack, None);
        Ok(())
    }

    #[test]
    fn chart_command_warns_when_base_is_ignored_while_stacked() -> TestResult {
        let mut state = open_chart_dataset("chart-stack-base", "x,a\n1,10\n2,20\n", "a")?;

        let output = state.execute("chart mark=bars stack=total base=100")?;
        assert!(
            output.message.contains("base 100 ignored while stacked"),
            "{}",
            output.message
        );
        assert_eq!(
            series_presentation(&state, 0).stack.as_deref(),
            Some("total")
        );
        assert_eq!(series_presentation(&state, 0).base, 100.0);

        // Setting base on an already-stacked series warns too.
        let output = state.execute("chart base=50")?;
        assert!(
            output.message.contains("base 50 ignored while stacked"),
            "{}",
            output.message
        );

        // A zero base or an unstacked series does not warn.
        let mut plain = open_chart_dataset("chart-base-plain", "x,a\n1,10\n2,20\n", "a")?;
        let output = plain.execute("chart mark=bars base=100")?;
        assert!(!output.message.contains("ignored"), "{}", output.message);
        Ok(())
    }

    #[test]
    fn chart_command_rejects_bad_series_references() -> TestResult {
        let mut state = open_chart_dataset("chart-bad-ref", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
        for (line, expected) in [
            ("chart series=nope mark=bars", "unknown series"),
            ("chart series=9 mark=bars", "out of range"),
            ("chart series= mark=bars", "needs a name"),
        ] {
            let error = state.execute(line).unwrap_err();
            assert!(error.to_string().contains(expected), "`{line}`: {error}");
        }

        let mut ambiguous = CoreState::new();
        ambiguous.data = Some(Dataset::new(
            "dup",
            vec![
                NamedSeries::new(
                    "dup",
                    Series::new(
                        vec![Point { x: 1.0, y: 1.0 }],
                        AxisKind::ContinuousNumeric,
                        KeyKind::Number,
                    ),
                ),
                NamedSeries::new(
                    "dup",
                    Series::new(
                        vec![Point { x: 1.0, y: 2.0 }],
                        AxisKind::ContinuousNumeric,
                        KeyKind::Number,
                    ),
                ),
            ],
        ));
        let error = ambiguous.execute("chart series=dup mark=bars").unwrap_err();
        assert!(error.to_string().contains("ambiguous series"));
        Ok(())
    }

    #[test]
    fn chart_command_resolves_omitted_series() -> TestResult {
        let mut single = open_chart_dataset("chart-single", "x,close\n1,10\n2,20\n", "close")?;
        single.execute("chart mark=scatter")?;
        assert_eq!(series_presentation(&single, 0).mark, MarkKind::Scatter);

        let mut many = open_chart_dataset("chart-many", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
        let error = many.execute("chart mark=scatter").unwrap_err();
        let message = error.to_string();
        assert!(message.contains("dataset has 2 series"), "{message}");
        assert!(message.contains("a, b"), "{message}");

        let mut empty = CoreState::new();
        let error = empty.execute("chart mark=scatter").unwrap_err();
        assert!(error.to_string().contains("no dataset"));

        let error = many.execute("chart series=a").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("needs at least one series option")
        );
        let error = many.execute("chart axis=false series=a").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("needs at least one series option")
        );
        assert_eq!(many.chart_style(), ChartStyle::default());
        Ok(())
    }

    #[test]
    fn chart_command_applies_every_series_key_and_clears_color_and_stack() -> TestResult {
        let mut state = open_chart_dataset("chart-all-keys", "x,close\n1,10\n2,20\n", "close")?;
        state.execute(
            "chart mark=bars color=#112233 line-width=1.5 line-style=dotted fill-alpha=0.4 base=100 step=true y-axis=left log=true stack=vol visible=false",
        )?;
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.mark, MarkKind::Bars);
        assert_eq!(presentation.color, Some(Color::hex(0x112233)));
        assert_eq!(presentation.line_width, 1.5);
        assert_eq!(presentation.line_style, LineStyle::Dotted);
        assert_eq!(presentation.fill_alpha, Some(0.4));
        assert_eq!(presentation.base, 100.0);
        assert!(presentation.step);
        assert_eq!(presentation.y_axis, YAxis::Left);
        assert!(presentation.log);
        assert_eq!(presentation.stack.as_deref(), Some("vol"));
        assert!(!presentation.visible);

        state.execute("chart color= stack=")?;
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.color, None);
        assert_eq!(presentation.stack, None);
        Ok(())
    }

    #[test]
    fn chart_color_sets_up_and_down_colors() -> TestResult {
        let mut state = open_chart_dataset("chart-color-pair", "x,a\n1,10\n2,20\n", "a")?;

        state.execute("chart color=#112233")?;
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.color, Some(Color::hex(0x112233)));
        assert_eq!(presentation.down_color, None);

        // Whitespace around the two elements is trimmed.
        state.execute("chart color=\"#112233, #445566\"")?;
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.color, Some(Color::hex(0x112233)));
        assert_eq!(presentation.down_color, Some(Color::hex(0x445566)));

        // A single color leaves the down color untouched.
        state.execute("chart color=#aabbcc")?;
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.color, Some(Color::hex(0xaabbcc)));
        assert_eq!(presentation.down_color, Some(Color::hex(0x445566)));

        // Only the down side is set; up stays untouched.
        state.execute("chart color=,#ddeeff")?;
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.color, Some(Color::hex(0xaabbcc)));
        assert_eq!(presentation.down_color, Some(Color::hex(0xddeeff)));

        // Only the up side is set; down stays untouched.
        state.execute("chart color=#010203,")?;
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.color, Some(Color::hex(0x010203)));
        assert_eq!(presentation.down_color, Some(Color::hex(0xddeeff)));

        // A fully empty value clears both sides.
        let output = state.execute("chart color=")?;
        assert!(
            output.message.contains("color palette"),
            "{}",
            output.message
        );
        assert!(
            output.message.contains("down palette"),
            "{}",
            output.message
        );
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.color, None);
        assert_eq!(presentation.down_color, None);
        Ok(())
    }

    #[test]
    fn chart_color_rejects_more_than_two_colors_atomically() -> TestResult {
        let mut state = open_chart_dataset("chart-color-atomic", "x,a\n1,10\n2,20\n", "a")?;
        let revision = state.presentation_revision();
        let before = series_presentation(&state, 0).clone();

        let error = state
            .execute("chart color=#112233,#445566,#778899")
            .unwrap_err();
        assert!(
            error.to_string().contains("at most two colors"),
            "{}",
            error
        );
        assert_eq!(state.presentation_revision(), revision);
        assert_eq!(series_presentation(&state, 0), &before);
        Ok(())
    }

    #[test]
    fn chart_command_sets_band() -> TestResult {
        let mut state = open_chart_dataset("chart-band", "x,a\n1,10\n2,20\n", "a")?;
        let output = state.execute("chart mark=bars band=0.5")?;
        assert!(output.message.contains("mark bars"), "{}", output.message);
        assert!(output.message.contains("band 0.5"), "{}", output.message);
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.mark, MarkKind::Bars);
        assert_eq!(presentation.band, Some(0.5));
        Ok(())
    }

    #[test]
    fn chart_command_rejects_removed_histogram_and_bins() -> TestResult {
        let mut state = open_chart_dataset("chart-removed-histogram", "x,a\n1,10\n2,20\n", "a")?;
        let revision = state.presentation_revision();
        let before = series_presentation(&state, 0).clone();

        for line in ["chart mark=histogram", "chart bins=20"] {
            assert!(
                state.execute(line).is_err(),
                "expected an error for `{line}`"
            );
            assert_eq!(
                state.presentation_revision(),
                revision,
                "revision changed after `{line}`"
            );
            assert_eq!(
                series_presentation(&state, 0),
                &before,
                "series changed after `{line}`"
            );
        }
        Ok(())
    }

    #[test]
    fn chart_command_rejects_bad_band_atomically() -> TestResult {
        let mut state = open_chart_dataset("chart-band-atomic", "x,a\n1,10\n2,20\n", "a")?;
        let revision = state.presentation_revision();
        let before = series_presentation(&state, 0).clone();

        for line in ["chart band=0", "chart band=1.5", "chart band=nan"] {
            assert!(
                state.execute(line).is_err(),
                "expected an error for `{line}`"
            );
            assert_eq!(
                state.presentation_revision(),
                revision,
                "revision changed after `{line}`"
            );
            assert_eq!(
                series_presentation(&state, 0),
                &before,
                "series changed after `{line}`"
            );
        }
        Ok(())
    }

    #[test]
    fn chart_command_is_atomic_on_invalid_values() -> TestResult {
        let mut state = open_chart_dataset("chart-atomic", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
        let style = state.chart_style();
        let revision = state.presentation_revision();
        let first = series_presentation(&state, 0).clone();
        let second = series_presentation(&state, 1).clone();

        for line in [
            "chart",
            "chart grid=false extra",
            "chart mark=stars",
            "chart color=red",
            "chart line-width=0",
            "chart line-width=nan",
            "chart line-style=wavy",
            "chart fill-alpha=1.5",
            "chart fill-alpha=-0.1",
            "chart fill-alpha=nan",
            "chart base=nan",
            "chart base=inf",
            "chart step=maybe",
            "chart y-axis=top",
            "chart grid=maybe",
            "chart axis=false mark=stars",
            "chart series=nope mark=bars",
            "chart series=9 mark=bars",
            "chart series=a",
            "chart series=a grid=false",
        ] {
            assert!(
                state.execute(line).is_err(),
                "expected an error for `{line}`"
            );
            assert_eq!(state.chart_style(), style, "style changed after `{line}`");
            assert_eq!(
                state.presentation_revision(),
                revision,
                "revision changed after `{line}`"
            );
            assert_eq!(
                series_presentation(&state, 0),
                &first,
                "series a changed after `{line}`"
            );
            assert_eq!(
                series_presentation(&state, 1),
                &second,
                "series b changed after `{line}`"
            );
        }
        Ok(())
    }

    #[test]
    fn chart_command_log_conflict_names_the_series() -> TestResult {
        let mut state = open_chart_dataset("chart-log", "x,a,b\n1,10,0\n2,20,5\n", "a,b")?;
        let error = state.execute("chart series=a log=true").unwrap_err();
        let message = error.to_string();
        assert!(message.contains("log axis"), "{message}");
        assert!(message.contains("`b`"), "{message}");
        assert!(!series_presentation(&state, 0).log);

        let mut single = open_chart_dataset("chart-log-self", "x,a\n1,0\n2,5\n", "a")?;
        let error = single.execute("chart log=true").unwrap_err();
        assert!(error.to_string().contains("`a`"), "{error}");

        let mut hidden = open_chart_dataset("chart-log-hidden", "x,a,b\n1,10,0\n2,20,5\n", "a,b")?;
        hidden.execute("chart series=b visible=false")?;
        hidden.execute("chart series=a log=true")?;
        assert!(series_presentation(&hidden, 0).log);
        Ok(())
    }

    #[test]
    fn chart_command_combines_chart_and_series_keys() -> TestResult {
        let mut state = open_chart_dataset("chart-combined", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
        let output = state.execute("chart grid=false series=a mark=scatter")?;
        assert!(output.message.contains("chart grid off"));
        assert!(output.message.contains("series a: mark scatter"));
        assert_eq!(state.chart_style().x.grid, Some(false));
        assert_eq!(state.chart_style().left.grid, Some(false));
        assert_eq!(state.chart_style().right.grid, Some(false));
        assert_eq!(series_presentation(&state, 0).mark, MarkKind::Scatter);
        Ok(())
    }

    #[test]
    fn chart_command_is_case_insensitive_and_has_alias() -> TestResult {
        let mut state = CoreState::new();
        state.execute("CHART GRID=FALSE AXIS-LINE=YES")?;
        assert_eq!(state.chart_style().x.grid, Some(false));
        assert_eq!(state.chart_style().left.grid, Some(false));
        assert_eq!(state.chart_style().right.grid, Some(false));
        assert_eq!(state.chart_style().x.line_visible, Some(true));

        state.execute("c AXIS=AUTO")?;
        assert_eq!(state.chart_style().x.visible, None);
        assert_eq!(state.chart_style().left.visible, None);
        assert_eq!(state.chart_style().right.visible, None);
        Ok(())
    }

    #[test]
    fn chart_command_axes_selector_targets_axis_keys() -> TestResult {
        let mut state = CoreState::new();

        // x targets only the horizontal axis.
        state.execute("chart axes=x axis=false axis-line=true")?;
        let style = state.chart_style();
        assert_eq!(style.x.visible, Some(false));
        assert_eq!(style.x.line_visible, Some(true));
        assert_eq!(style.left, AxisStyle::default());
        assert_eq!(style.right, AxisStyle::default());

        // left / right target only their own Y side.
        state.execute("chart axes=left axis=false")?;
        assert_eq!(state.chart_style().left.visible, Some(false));
        assert_eq!(
            state.chart_style().x,
            AxisStyle {
                visible: Some(false),
                line_visible: Some(true),
                grid: None,
            },
            "axes=left must not touch X"
        );
        assert_eq!(state.chart_style().right, AxisStyle::default());
        state.execute("chart axes=right axis=false")?;
        assert_eq!(state.chart_style().right.visible, Some(false));
        assert_eq!(state.chart_style().left.visible, Some(false));

        // y targets both Y sides, all targets every axis.
        let mut both = CoreState::new();
        both.execute("chart axes=y axis-line=true")?;
        assert_eq!(both.chart_style().x, AxisStyle::default());
        assert_eq!(both.chart_style().left.line_visible, Some(true));
        assert_eq!(both.chart_style().right.line_visible, Some(true));

        let mut all = CoreState::new();
        all.execute("chart axes=all axis=false")?;
        assert_eq!(all.chart_style(), all_axes(Some(false), None, None));
        Ok(())
    }

    #[test]
    fn chart_command_default_axes_selector_is_all() -> TestResult {
        let mut explicit = CoreState::new();
        explicit.execute("chart axes=all grid=false")?;
        let mut omitted = CoreState::new();
        omitted.execute("chart grid=false")?;
        assert_eq!(omitted.chart_style(), explicit.chart_style());
        assert_eq!(omitted.chart_style(), all_axes(None, None, Some(false)));
        Ok(())
    }

    #[test]
    fn chart_command_grid_y_selector_drives_both_y_axes() -> TestResult {
        let mut x_only = CoreState::new();
        x_only.execute("chart axes=x grid=false")?;
        assert_eq!(x_only.chart_style().x.grid, Some(false));
        assert_eq!(x_only.chart_style().left.grid, None);
        assert_eq!(x_only.chart_style().right.grid, None);

        for selector in ["y", "left", "right"] {
            let mut state = CoreState::new();
            state.execute(&format!("chart axes={selector} grid=false"))?;
            let style = state.chart_style();
            assert_eq!(style.x.grid, None, "axes={selector} touched X");
            assert_eq!(style.left.grid, Some(false), "axes={selector} left");
            assert_eq!(style.right.grid, Some(false), "axes={selector} right");
        }
        Ok(())
    }

    #[test]
    fn chart_command_rejects_bad_axes_usage() -> TestResult {
        let mut state = open_chart_dataset("chart-axes-bad", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
        let style = state.chart_style();
        let revision = state.presentation_revision();

        let error = state.execute("chart axes=top grid=false").unwrap_err();
        let message = error.to_string();
        assert!(message.contains("unknown axes"), "{message}");
        assert!(message.contains("all, x, left, right or y"), "{message}");

        // axes without a chart key is rejected, including series-only usage.
        let error = state.execute("chart axes=x").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("needs at least one chart option"),
            "{error}"
        );
        let error = state
            .execute("chart axes=x series=a mark=bars")
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("needs at least one chart option"),
            "{error}"
        );

        assert_eq!(
            state.chart_style(),
            style,
            "style changed after a rejected axes command"
        );
        assert_eq!(state.presentation_revision(), revision);
        Ok(())
    }

    #[test]
    fn chart_command_combines_axes_chart_and_series_keys() -> TestResult {
        let mut state =
            open_chart_dataset("chart-axes-combined", "x,a,b\n1,10,100\n2,20,200\n", "a,b")?;
        let output = state.execute("chart axes=left axis=false series=a mark=scatter")?;
        assert!(output.message.contains("axes left"));
        assert!(output.message.contains("axis off"));
        assert!(output.message.contains("series a: mark scatter"));
        assert_eq!(state.chart_style().left.visible, Some(false));
        assert_eq!(state.chart_style().x.visible, None);
        assert_eq!(state.chart_style().right.visible, None);
        assert_eq!(series_presentation(&state, 0).mark, MarkKind::Scatter);
        Ok(())
    }

    #[test]
    fn chart_command_axes_list_targets_each_listed_axis() -> TestResult {
        let mut state = CoreState::new();
        state.execute("chart axes=x,right grid=false axis-line=true")?;
        let style = state.chart_style();
        // Any Y selector drives both Y sides for the shared horizontal grid.
        assert_eq!(style.x.grid, Some(false));
        assert_eq!(style.right.grid, Some(false));
        assert_eq!(style.left.grid, Some(false));
        assert_eq!(style.x.line_visible, Some(true));
        assert_eq!(style.right.line_visible, Some(true));
        assert_eq!(style.left.line_visible, None);
        Ok(())
    }

    #[test]
    fn chart_command_series_list_applies_the_same_keys() -> TestResult {
        let mut state = open_chart_dataset(
            "chart-series-list",
            "x,a,b,c\n1,10,100,1000\n2,20,200,2000\n",
            "a,b,c",
        )?;
        let output = state.execute("chart series=1,3 mark=bars visible=false")?;
        assert!(
            output
                .message
                .contains("series a: mark bars, visible false")
        );
        assert!(
            output
                .message
                .contains("series c: mark bars, visible false")
        );
        assert_eq!(series_presentation(&state, 0).mark, MarkKind::Bars);
        assert_eq!(series_presentation(&state, 1).mark, MarkKind::Line);
        assert_eq!(series_presentation(&state, 2).mark, MarkKind::Bars);
        assert!(!series_presentation(&state, 0).visible);
        assert!(series_presentation(&state, 1).visible);
        assert!(!series_presentation(&state, 2).visible);

        // Names work too, and list order does not change the targets.
        state.execute("chart series=c,a line-style=dashed")?;
        assert_eq!(series_presentation(&state, 0).line_style, LineStyle::Dashed);
        assert_eq!(series_presentation(&state, 1).line_style, LineStyle::Solid);
        assert_eq!(series_presentation(&state, 2).line_style, LineStyle::Dashed);
        Ok(())
    }

    #[test]
    fn chart_command_rejects_bad_series_lists_atomically() -> TestResult {
        let mut state = open_chart_dataset(
            "chart-series-list-bad",
            "x,a,b\n1,10,100\n2,20,200\n",
            "a,b",
        )?;
        let style = state.chart_style();
        let revision = state.presentation_revision();
        let first = series_presentation(&state, 0).clone();
        let second = series_presentation(&state, 1).clone();

        for line in [
            "chart series=, mark=bars",
            "chart series=1,nope mark=bars",
            "chart series=0 mark=bars",
            "chart series=all mark=bars",
        ] {
            assert!(
                state.execute(line).is_err(),
                "expected an error for `{line}`"
            );
            assert_eq!(state.chart_style(), style, "style changed after `{line}`");
            assert_eq!(
                state.presentation_revision(),
                revision,
                "revision changed after `{line}`"
            );
            assert_eq!(
                series_presentation(&state, 0),
                &first,
                "a changed after `{line}`"
            );
            assert_eq!(
                series_presentation(&state, 1),
                &second,
                "b changed after `{line}`"
            );
        }
        Ok(())
    }

    #[test]
    fn help_chart_lists_the_command_and_category() -> TestResult {
        let mut state = CoreState::new();
        let detail = state.execute("help chart")?;
        assert!(
            detail
                .message
                .starts_with("chart [axes=<selector>] [series=<ref>] [key=value ...]")
        );
        for key in [
            "axes=<all|x|left|right|y>",
            "axis=<bool|auto>",
            "axis-line=<bool|auto>",
            "grid=<bool|auto>",
            "volume=<bool>",
            "series=<name|n>",
            "mark=<line|area|scatter|bars|candles|ohlc-bars>",
            "color=<#rrggbb[,<#rrggbb>]|empty>",
            "line-width=<n>",
            "line-style=<solid|dashed|dotted>",
            "fill-alpha=<0..1>",
            "base=<n>",
            "step=<bool>",
            "y-axis=<left|right>",
            "log=<bool>",
            "stack=<name|empty>",
            "visible=<bool>",
            "band=<0..=1>",
        ] {
            assert!(
                detail.message.contains(key),
                "help chart missing `{key}`:\n{}",
                detail.message
            );
        }
        assert!(detail.message.contains("aliases: c"));
        assert!(detail.message.contains("category: Chart & Series"));

        let catalog = state.execute("help")?;
        assert!(catalog.message.contains("\n\nChart & Series\n"));
        assert!(catalog.message.contains("chart [axes=<selector>]"));
        assert_eq!(CATALOG.len(), 20);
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

    fn open_ohlc_fixture() -> Result<CoreState, Box<dyn std::error::Error>> {
        let path = quote(&fixture("ohlc.csv").to_string_lossy());
        let mut state = CoreState::new();
        state.execute(&format!(
            "open {path} ohlc=open,high,low,close volume=volume"
        ))?;
        Ok(state)
    }

    #[test]
    fn ohlc_accepts_right_value_axis_and_x_navigation() -> TestResult {
        let mut state = open_ohlc_fixture()?;

        state.execute("range 1704153600 1704171600 axis=right")?;
        let right = state.axis_view(ViewAxis::Right);
        assert_eq!(right.mode, ViewMode::Manual);
        assert_eq!((right.min, right.max), (1_704_153_600.0, 1_704_171_600.0));

        state.execute("zoom 2 axis=right")?;
        let right = state.axis_view(ViewAxis::Right);
        assert_eq!(right.mode, ViewMode::Manual);
        assert!((right.min - 1_704_158_100.0).abs() < 1e-6);
        assert!((right.max - 1_704_167_100.0).abs() < 1e-6);

        state.execute("pan 1 2")?;
        let right = state.axis_view(ViewAxis::Right);
        assert_eq!(right.mode, ViewMode::Manual);
        assert!((right.min - 1_704_158_102.0).abs() < 1e-6);
        assert!((right.max - 1_704_167_102.0).abs() < 1e-6);

        state.execute("pan 1 2 axis=right")?;
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);

        state.execute("view axis=right mode=manual")?;
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);

        state.execute("range 1704153600 1704171600")?;
        let x = state.axis_view(ViewAxis::X);
        assert_eq!(x.mode, ViewMode::Manual);
        assert_eq!((x.min, x.max), (1_704_153_600.0, 1_704_171_600.0));

        state.execute("zoom 2")?;
        state.execute("pan 100")?;
        state.execute("fit")?;
        assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Auto);
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Auto);
        let status = state.execute("status")?;
        assert!(
            status.message.contains("(left n/a on OHLC)"),
            "{}",
            status.message
        );
        Ok(())
    }

    #[test]
    fn ohlc_rejects_left_value_axis() -> TestResult {
        let mut state = open_ohlc_fixture()?;
        let before = state.view;

        for (command, expected) in [
            (
                "range 0 10 axis=left",
                "range: the left value axis is not available on OHLC datasets; use axis=right",
            ),
            (
                "zoom 2 axis=left",
                "zoom: the left value axis is not available on OHLC datasets; use axis=right",
            ),
            (
                "view axis=left mode=manual",
                "view: the left value axis is not available on OHLC datasets; use axis=right",
            ),
            (
                "pan 1 1 axis=left",
                "pan: the left value axis is not available on OHLC datasets; use axis=right",
            ),
            (
                "fit axes=left",
                "fit: the left value axis is not available on OHLC datasets; use axes=all, axes=x or axes=right",
            ),
        ] {
            assert!(
                matches!(state.execute(command), Err(CommandError::Execution(message)) if message == expected),
                "accepted {command}"
            );
            assert_eq!(state.view, before, "view changed after `{command}`");
        }
        Ok(())
    }

    #[test]
    fn ohlc_chart_supports_color_visible_axis_grid() -> TestResult {
        let mut state = open_ohlc_fixture()?;
        let generation = state.data_generation();

        state.execute("chart color=#8ec07c")?;
        assert_eq!(
            series_presentation(&state, 0).color,
            Some(Color::rgb(0x8e, 0xc0, 0x7c))
        );

        state.execute("chart visible=false")?;
        assert!(!series_presentation(&state, 0).visible);

        state.execute("chart axes=x grid=false")?;
        let style = state.chart_style();
        assert_eq!(style.x.grid, Some(false));
        assert_eq!(style.left.grid, None);
        assert_eq!(style.right.grid, None);

        state.execute("chart axes=right axis=false")?;
        let style = state.chart_style();
        assert_eq!(style.right.visible, Some(false));
        assert_eq!(style.x.visible, None);
        assert_eq!(style.left.visible, None);

        state.execute("chart axis=auto")?;
        let style = state.chart_style();
        assert_eq!(style.x.visible, None);
        assert_eq!(style.left.visible, None);
        assert_eq!(style.right.visible, None);

        assert_eq!(state.data_generation(), generation);
        Ok(())
    }

    #[test]
    fn ohlc_chart_toggles_the_volume_overlay() -> TestResult {
        let mut state = open_ohlc_fixture()?;
        assert!(state.chart_style().volume);

        let output = state.execute("chart volume=false")?;
        assert!(
            output.message.contains("chart volume false"),
            "{}",
            output.message
        );
        assert!(!state.chart_style().volume);

        let output = state.execute("chart volume=yes")?;
        assert!(
            output.message.contains("chart volume true"),
            "{}",
            output.message
        );
        assert!(state.chart_style().volume);
        Ok(())
    }

    #[test]
    fn volume_is_rejected_on_plain_datasets_and_without_an_axis_option() -> TestResult {
        let mut state = open_chart_dataset("chart-volume-plain", "x,a\n1,10\n2,20\n", "a")?;
        let style = state.chart_style();
        let error = state.execute("chart volume=false").unwrap_err();
        assert_eq!(
            error.to_string(),
            "chart: volume is only available for OHLC datasets"
        );
        assert_eq!(state.chart_style(), style);

        // `volume` is chart-level but not axis-scoped, so `axes=` still needs a
        // real axis option next to it.
        let mut ohlc = open_ohlc_fixture()?;
        let style = ohlc.chart_style();
        let error = ohlc.execute("chart axes=x volume=false").unwrap_err();
        assert_eq!(
            error.to_string(),
            "chart: axes= needs at least one chart option (axis, axis-line, grid)"
        );
        assert_eq!(ohlc.chart_style(), style);
        Ok(())
    }

    #[test]
    fn ohlc_defaults_to_candles_and_accepts_every_mark() -> TestResult {
        let mut state = open_ohlc_fixture()?;
        assert_eq!(series_presentation(&state, 0).mark, MarkKind::Candles);

        for (token, kind) in [
            ("candles", MarkKind::Candles),
            ("line", MarkKind::Line),
            ("area", MarkKind::Area),
            ("scatter", MarkKind::Scatter),
            ("bars", MarkKind::Bars),
            ("ohlc-bars", MarkKind::OhlcBars),
            ("ohlc", MarkKind::OhlcBars),
        ] {
            state.execute(&format!("chart mark={token}"))?;
            assert_eq!(series_presentation(&state, 0).mark, kind, "mark={token}");
        }

        // `fill-alpha` applies to every OHLC mark; `base` needs `area`/`bars`.
        state.execute("chart fill-alpha=0.4")?;
        assert_eq!(series_presentation(&state, 0).fill_alpha, Some(0.4));
        state.execute("chart mark=area base=100")?;
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.base, 100.0);
        Ok(())
    }

    #[test]
    fn candles_mark_is_rejected_on_plain_datasets() -> TestResult {
        let mut state = open_chart_dataset("chart-candles-plain", "x,a\n1,10\n2,20\n", "a")?;
        let before = series_presentation(&state, 0).clone();

        let error = state.execute("chart mark=candles").unwrap_err();
        assert_eq!(
            error.to_string(),
            "chart: mark=candles is only available for OHLC datasets"
        );
        assert_eq!(series_presentation(&state, 0), &before);

        let error = state.execute("chart mark=ohlc-bars").unwrap_err();
        assert_eq!(
            error.to_string(),
            "chart: mark=ohlc-bars is only available for OHLC datasets"
        );
        assert_eq!(series_presentation(&state, 0), &before);
        Ok(())
    }

    #[test]
    fn ohlc_chart_rejects_inapplicable_keys() -> TestResult {
        let mut state = open_ohlc_fixture()?;
        let style = state.chart_style();
        let presentation = series_presentation(&state, 0).clone();

        // These stay unavailable on OHLC datasets for every mark.
        for key in ["y-axis=left", "stack=x", "band=0.5"] {
            let command = format!("chart {key}");
            assert!(
                matches!(state.execute(&command), Err(CommandError::Execution(message)) if message.contains("not applicable to OHLC datasets")),
                "accepted {command}"
            );
            assert_eq!(
                state.chart_style(),
                style,
                "style changed after `{command}`"
            );
            assert_eq!(
                series_presentation(&state, 0),
                &presentation,
                "presentation changed after `{command}`"
            );
        }

        // Candles (the default) do not apply the close-projection-only keys.
        for (option, expected) in [
            (
                "line-width=2",
                "chart: line-width is not applicable to mark=candles on OHLC datasets",
            ),
            (
                "line-style=dashed",
                "chart: line-style is not applicable to mark=candles on OHLC datasets",
            ),
            (
                "step=true",
                "chart: step is not applicable to mark=candles on OHLC datasets",
            ),
            (
                "base=1",
                "chart: base is not applicable to mark=candles on OHLC datasets",
            ),
        ] {
            let command = format!("chart {option}");
            assert!(
                matches!(state.execute(&command), Err(CommandError::Execution(message)) if message == expected),
                "accepted {command}"
            );
            assert_eq!(
                state.chart_style(),
                style,
                "style changed after `{command}`"
            );
            assert_eq!(
                series_presentation(&state, 0),
                &presentation,
                "presentation changed after `{command}`"
            );
        }

        // `fill-alpha` is supported on OHLC and changes the series.
        state.execute("chart fill-alpha=0.5")?;
        assert_eq!(series_presentation(&state, 0).fill_alpha, Some(0.5));

        // `axis-line` is supported on OHLC: it changes the chart-level style.
        state.execute("chart axes=right axis-line=false")?;
        assert_eq!(state.chart_style().right.line_visible, Some(false));
        state.execute("chart axes=x axis-line=true")?;
        assert_eq!(state.chart_style().x.line_visible, Some(true));
        Ok(())
    }

    #[test]
    fn ohlc_chart_accepts_close_keys_on_the_matching_marks() -> TestResult {
        let mut state = open_ohlc_fixture()?;

        // Area: line-width, line-style, step, base and log all apply.
        state.execute(
            "chart mark=area line-width=3 line-style=dashed step=true base=100 log=true",
        )?;
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.mark, MarkKind::Area);
        assert_eq!(presentation.line_width, 3.0);
        assert_eq!(presentation.line_style, LineStyle::Dashed);
        assert!(presentation.step);
        assert_eq!(presentation.base, 100.0);
        assert!(presentation.log);

        // Bars: base and fill-alpha apply.
        state.execute("chart mark=bars base=50 fill-alpha=0.4")?;
        let presentation = series_presentation(&state, 0);
        assert_eq!(presentation.mark, MarkKind::Bars);
        assert_eq!(presentation.base, 50.0);
        assert_eq!(presentation.fill_alpha, Some(0.4));

        // Scatter: marker-size is the marker diameter.
        state.execute("chart mark=scatter marker-size=5")?;
        assert_eq!(series_presentation(&state, 0).marker_size, Some(5.0));

        // `log=false` is always accepted, even on non-positive prices.
        state.execute("chart log=false")?;
        assert!(!series_presentation(&state, 0).log);
        Ok(())
    }

    #[test]
    fn ohlc_chart_rejects_close_keys_by_mark() -> TestResult {
        let mut state = open_ohlc_fixture()?;
        let presentation = series_presentation(&state, 0).clone();

        for (command, expected) in [
            (
                "chart mark=candles line-width=2",
                "chart: line-width is not applicable to mark=candles on OHLC datasets",
            ),
            (
                "chart mark=ohlc-bars line-width=2",
                "chart: line-width is not applicable to mark=ohlc-bars on OHLC datasets",
            ),
            (
                "chart mark=scatter line-style=dashed",
                "chart: line-style is not applicable to mark=scatter on OHLC datasets",
            ),
            (
                "chart mark=bars line-style=dashed",
                "chart: line-style is not applicable to mark=bars on OHLC datasets",
            ),
            (
                "chart mark=scatter step=true",
                "chart: step is not applicable to mark=scatter on OHLC datasets",
            ),
            (
                "chart mark=bars step=true",
                "chart: step is not applicable to mark=bars on OHLC datasets",
            ),
            (
                "chart mark=line base=1",
                "chart: base is not applicable to mark=line on OHLC datasets",
            ),
            (
                "chart mark=scatter line-width=5",
                "chart: line-width is not applicable to scatter marks; use marker-size",
            ),
            (
                "chart mark=line marker-size=5",
                "chart: marker-size is only applicable to scatter marks",
            ),
        ] {
            assert!(
                matches!(state.execute(command), Err(CommandError::Execution(message)) if message == expected),
                "accepted {command}"
            );
            assert_eq!(
                series_presentation(&state, 0),
                &presentation,
                "presentation changed after `{command}`"
            );
        }
        Ok(())
    }

    #[test]
    fn ohlc_log_rejects_non_positive_prices() -> TestResult {
        let dataset = temp_file("ohlc-log-negative", "csv");
        std::fs::write(
            &dataset,
            "time,open,high,low,close\n2024-01-02T00:00:00Z,100,110,95,105\n2024-01-02T01:00:00Z,105,112,-1,108\n",
        )?;
        let mut state = CoreState::new();
        state.execute(&format!(
            "open {} datetime-column=time ohlc=open,high,low,close",
            quote(&dataset.to_string_lossy())
        ))?;
        let _ = std::fs::remove_file(&dataset);
        let before = series_presentation(&state, 0).clone();

        let error = state.execute("chart log=true").unwrap_err();
        assert_eq!(
            error.to_string(),
            "chart: log axis needs positive prices; series `ohlc` has non-positive lows"
        );
        assert_eq!(series_presentation(&state, 0), &before);

        // Disabling log is always accepted.
        state.execute("chart log=false")?;
        assert!(!series_presentation(&state, 0).log);
        Ok(())
    }

    #[test]
    fn ohlc_annotations_are_accepted() -> TestResult {
        let mut state = open_ohlc_fixture()?;

        state.execute("vline 1704153600")?;
        state.execute("hline 100")?;
        state.execute("zone 1704153600 1704171600")?;
        assert_eq!(state.annotations().len(), 3);

        assert!(matches!(
            state.execute("hline 100 axis=left"),
            Err(CommandError::Execution(message))
                if message == "hline: the left value axis is not available on OHLC datasets; use axis=right"
        ));
        assert_eq!(state.annotations().len(), 3);

        assert!(state.execute("status")?.message.contains("annotations: 3"));
        Ok(())
    }

    #[test]
    fn failed_ohlc_open_keeps_previous_bars() -> TestResult {
        let path = quote(&fixture("ohlc.csv").to_string_lossy());
        let mut state = CoreState::new();
        state.execute(&format!(
            "open {path} ohlc=open,high,low,close volume=volume"
        ))?;
        let before = state.data_range();

        assert!(matches!(
            state.execute(&format!("open {path} ohlc=open,high,low,close y=close")),
            Err(CommandError::Execution(_))
        ));
        assert_eq!(state.data_range(), before);
        assert!(state.data().is_some_and(Dataset::has_bars));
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
}
