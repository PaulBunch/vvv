// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Static command catalog: names, aliases, syntax, summaries and categories.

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
        name: "range-mode",
        aliases: &[],
        syntax: "range-mode axis=<id> mode=<auto|manual>",
        summary: concat!(
            "Switch one axis between an automatic and a manual range without changing it.\n",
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
pub(super) fn help_catalog_message(commands: &[&'static CommandSpec]) -> String {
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
pub(super) fn help_detail_message(spec: &CommandSpec) -> String {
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
