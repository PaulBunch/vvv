// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Static command catalog: names, aliases, syntax, metadata, availability and
//! categories. This is the single source for help, completion and MCP schemas.

use crate::CoreState;

use super::syntax::Command;

/// Catalog grouping shown by `help`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// Loading and parsing profiles.
    DataSession,
    /// Ranges, zoom, and panning.
    Viewport,
    /// Logical-coordinate annotations.
    Annotations,
    /// Series composition and presentation.
    Series,
    /// View lifecycle, layout and synchronization.
    ViewsLayout,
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
            Self::Series => "Series",
            Self::ViewsLayout => "Views & Layout",
            Self::Control => "Introspection & Control",
        }
    }
}

/// Domain kind of a positional argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    /// File path.
    Path,
    /// Numeric operand.
    Number,
    /// Domain coordinate (number, ISO-8601 time or duration).
    Coordinate,
    /// Name or identifier.
    Name,
    /// Free text.
    Text,
}

impl ValueKind {
    /// Short token used by help output.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Number => "number",
            Self::Coordinate => "coordinate",
            Self::Name => "name",
            Self::Text => "text",
        }
    }
}

/// One positional argument accepted by a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PositionalSpec {
    /// Positional placeholder shown in help.
    pub name: &'static str,
    /// Whether the argument is required.
    pub required: bool,
    /// Value kind.
    pub kind: ValueKind,
}

/// One `key=value` option accepted by a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionSpec {
    /// Option key.
    pub key: &'static str,
    /// Value syntax after `=`.
    pub value: &'static str,
    /// Short description.
    pub summary: &'static str,
}

/// One selector accepted by a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectorSpec {
    /// Selector key (`view`, `axis`, etc.).
    pub key: &'static str,
    /// Value syntax after `=`.
    pub value: &'static str,
    /// Whether the selector accepts a comma-separated Multi-target list.
    pub multi: bool,
    /// Short description.
    pub summary: &'static str,
}

/// Targeting class of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetClass {
    /// Session, application or profile-store command without a view target.
    Global,
    /// Addressed to the focused view or an explicit view/derived target.
    Targeted,
    /// Data-and-session command that also places a result in a view or table.
    DataAndView,
}

/// Declarative availability precondition for the GUI prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// Always available.
    Always,
    /// Requires annotations on the focused view.
    NeedsAnnotations,
    /// Requires an active parsing profile.
    NeedsProfile,
}

/// Metadata for one command: identity, arguments, selectors, target and
/// availability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSpec {
    /// Canonical lowercase command name.
    pub name: &'static str,
    /// Alternative names, matched case-insensitively.
    pub aliases: &'static [&'static str],
    /// Argument syntax shown in help and completion.
    pub syntax: &'static str,
    /// Short one-line description.
    pub summary: &'static str,
    /// Catalog grouping.
    pub category: Category,
    /// Positional arguments in order.
    pub positionals: &'static [PositionalSpec],
    /// Non-selector `key=value` options.
    pub options: &'static [OptionSpec],
    /// Selectors accepted by the command.
    pub selectors: &'static [SelectorSpec],
    /// Targeting class.
    pub target: TargetClass,
    /// Availability precondition.
    pub availability: Availability,
    /// Example invocations for `help <command>`.
    pub examples: &'static [&'static str],
}

impl CommandSpec {
    /// Why this command cannot run against `core`, or `None` when available.
    ///
    /// Mirrors the execution preconditions the UI can check cheaply; execution
    /// still validates every argument in the core.
    #[must_use]
    pub fn unavailable_reason(&self, core: &CoreState) -> Option<&'static str> {
        match self.availability {
            Availability::Always => None,
            Availability::NeedsAnnotations => core
                .annotations()
                .is_empty()
                .then_some("No annotations to clear"),
            Availability::NeedsProfile => core.profile.is_none().then_some("No active profile"),
        }
    }

    /// Target-aware availability check for a parsed command.
    #[must_use]
    pub fn unavailable_reason_for(
        &self,
        core: &CoreState,
        command: &Command,
    ) -> Option<&'static str> {
        match self.availability {
            Availability::Always => None,
            Availability::NeedsProfile => core.profile.is_none().then_some("No active profile"),
            Availability::NeedsAnnotations => {
                let view = match command.options.get("view") {
                    Some(raw) => match core.resolve_view(Some(raw)) {
                        Ok(view) => Some(view),
                        Err(_) => return None,
                    },
                    None => core.focus_path().view,
                };
                match view {
                    Some(view) => core
                        .view_annotations_for(view)
                        .is_empty()
                        .then_some("No annotations to clear"),
                    None => Some("No annotations to clear"),
                }
            }
        }
    }
}

const OPEN_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        key: "profile",
        value: "<name>",
        summary: "Use a saved profile (exclusive with inline options)",
    },
    OptionSpec {
        key: "delimiter",
        value: "<char>",
        summary: "Field delimiter",
    },
    OptionSpec {
        key: "comment",
        value: "<char>",
        summary: "Comment-line marker",
    },
    OptionSpec {
        key: "trim",
        value: "<bool>",
        summary: "Trim surrounding whitespace",
    },
    OptionSpec {
        key: "header",
        value: "<bool>",
        summary: "First row holds column names",
    },
    OptionSpec {
        key: "datetime-column",
        value: "<col>",
        summary: "Datetime column used as X",
    },
    OptionSpec {
        key: "datetime-format",
        value: "<template>",
        summary: "Datetime format template",
    },
    OptionSpec {
        key: "zone",
        value: "<zone>",
        summary: "Time zone for zone-less datetimes",
    },
    OptionSpec {
        key: "epoch",
        value: "<s|ms>",
        summary: "Interpret X as Unix epoch seconds or millis",
    },
    OptionSpec {
        key: "x",
        value: "<col>",
        summary: "Source column used as X",
    },
    OptionSpec {
        key: "x-kind",
        value: "<kind>",
        summary: "Axis kind for X",
    },
    OptionSpec {
        key: "y",
        value: "<cols>",
        summary: "Comma-separated Y columns",
    },
    OptionSpec {
        key: "ohlc",
        value: "<cols>",
        summary: "Four OHLC columns (open,high,low,close)",
    },
    OptionSpec {
        key: "volume",
        value: "<col>",
        summary: "Volume column for OHLC bars",
    },
    OptionSpec {
        key: "exclude",
        value: "<cols>",
        summary: "Comma-separated columns to ignore",
    },
    OptionSpec {
        key: "number-locale",
        value: "<locale>",
        summary: "Numeric locale for decimal separators",
    },
    OptionSpec {
        key: "on-error",
        value: "<abort|ignore>",
        summary: "Malformed-row policy",
    },
    OptionSpec {
        key: "place",
        value: "<replace|new>",
        summary: "Placement mode (default new)",
    },
    OptionSpec {
        key: "split",
        value: "<left|right|top|bottom>",
        summary: "Placement side for place=new (default layout)",
    },
];

const OPEN_SELECTORS: &[SelectorSpec] = &[SelectorSpec {
    key: "view",
    value: "<id>",
    multi: false,
    summary: "Replace this existing view without moving focus",
}];

const VIEW_STYLE_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        key: "axis",
        value: "<bool|auto>",
        summary: "Axis visibility",
    },
    OptionSpec {
        key: "axis-line",
        value: "<bool|auto>",
        summary: "Axis-line visibility",
    },
    OptionSpec {
        key: "grid",
        value: "<bool|auto>",
        summary: "Grid visibility",
    },
    OptionSpec {
        key: "overlay-ratio",
        value: "<0..=1>",
        summary: "Auxiliary overlay height ratio",
    },
    OptionSpec {
        key: "ratio",
        value: "<0..1>",
        summary: "Pane height ratio (with pane=)",
    },
];

const VIEW_STYLE_SELECTORS: &[SelectorSpec] = &[
    SelectorSpec {
        key: "axes",
        value: "<bottom|top|left|right|x|y|all>",
        multi: true,
        summary: "Axes for view chrome keys",
    },
    VIEW_SELECTOR,
    PANE_SELECTOR,
];

const CURSOR_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        key: "lines",
        value: "<off|cross|horizontal|vertical>",
        summary: "Drawn crosshair line shape",
    },
    OptionSpec {
        key: "labels",
        value: "<bool>",
        summary: "Show crosshair coordinate labels",
    },
    OptionSpec {
        key: "highlight",
        value: "<bool>",
        summary: "Plot hover highlight",
    },
    OptionSpec {
        key: "icon",
        value: "<cross|arrow>",
        summary: "Mouse cursor icon over the view",
    },
    OptionSpec {
        key: "magnet",
        value: "<bool>",
        summary: "Snap the crosshair to the nearest drawn element",
    },
    OptionSpec {
        key: "magnet-radius",
        value: "<px>",
        summary: "Magnet snap radius in CSS px",
    },
];

const SERIES_STYLE_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        key: "mark",
        value: "<line|area|scatter|bars|candles|ohlc-bars>",
        summary: "Series mark",
    },
    OptionSpec {
        key: "color",
        value: "<#rrggbb[,<#rrggbb>]|empty>",
        summary: "Series up/down color",
    },
    OptionSpec {
        key: "line-width",
        value: "<n>",
        summary: "Line width",
    },
    OptionSpec {
        key: "marker-size",
        value: "<n>",
        summary: "Scatter marker size",
    },
    OptionSpec {
        key: "line-style",
        value: "<solid|dashed|dotted>",
        summary: "Line style",
    },
    OptionSpec {
        key: "fill-alpha",
        value: "<0..1>",
        summary: "Area/bar fill opacity",
    },
    OptionSpec {
        key: "base",
        value: "<n>",
        summary: "Bars/area baseline",
    },
    OptionSpec {
        key: "step",
        value: "<bool>",
        summary: "Step line",
    },
    OptionSpec {
        key: "y-axis",
        value: "<left|right>",
        summary: "Value axis side",
    },
    OptionSpec {
        key: "log",
        value: "<bool>",
        summary: "Logarithmic value axis",
    },
    OptionSpec {
        key: "stack",
        value: "<name|empty>",
        summary: "Stack group (bars/area)",
    },
    OptionSpec {
        key: "visible",
        value: "<bool>",
        summary: "Series visibility",
    },
    OptionSpec {
        key: "band",
        value: "<0..=1>",
        summary: "Bar slot width fraction",
    },
    OptionSpec {
        key: "volume",
        value: "<overlay|pane|off|bool>",
        summary: "OHLC volume mode",
    },
    CONFIRM_OPTION,
];

const SERIES_STYLE_SELECTORS: &[SelectorSpec] = &[VIEW_SELECTOR, SERIES_SELECTOR, PANE_SELECTOR];

const SERIES_ADD_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        key: "x",
        value: "<col>",
        summary: "Source column used as X",
    },
    OptionSpec {
        key: "x-kind",
        value: "<kind>",
        summary: "Axis kind for X",
    },
    OptionSpec {
        key: "y",
        value: "<cols>",
        summary: "Comma-separated Y columns",
    },
    OptionSpec {
        key: "ohlc",
        value: "<cols>",
        summary: "Four OHLC columns (open,high,low,close)",
    },
    OptionSpec {
        key: "volume",
        value: "<col>",
        summary: "Volume column for OHLC bars",
    },
    OptionSpec {
        key: "exclude",
        value: "<cols>",
        summary: "Comma-separated columns to ignore",
    },
    OptionSpec {
        key: "datetime-column",
        value: "<col>",
        summary: "Datetime column used as X",
    },
];

const SERIES_ADD_SELECTORS: &[SelectorSpec] = &[
    VIEW_SELECTOR,
    SelectorSpec {
        key: "dataset",
        value: "<id|name>",
        multi: false,
        summary: "Registered dataset supplying the series",
    },
];

const TABLE_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        key: "numbers",
        value: "<bool>",
        summary: "Row-number gutter",
    },
    OptionSpec {
        key: "pad",
        value: "<n>",
        summary: "Column gap (>= 1)",
    },
    OptionSpec {
        key: "hide",
        value: "<columns>",
        summary: "Hidden columns (empty shows all)",
    },
    OptionSpec {
        key: "search",
        value: "<text>",
        summary: "Search filter (empty clears)",
    },
];

const TABLE_SELECTORS: &[SelectorSpec] = &[
    VIEW_SELECTOR,
    SelectorSpec {
        key: "dataset",
        value: "<id|name>",
        multi: false,
        summary: "Dataset shown in the table view",
    },
];

const CONFIRM_OPTION: OptionSpec = OptionSpec {
    key: "confirm",
    value: "<true>",
    summary: "Explicit opt-in for a destructive command",
};

const SERIES_SELECTOR: SelectorSpec = SelectorSpec {
    key: "series",
    value: "<id|name>",
    multi: true,
    summary: "Series selection (comma-separated Multi-target)",
};

const PANE_SELECTOR: SelectorSpec = SelectorSpec {
    key: "pane",
    value: "<id>",
    multi: false,
    summary: "Chart pane (1 primary; 2 volume pane when available)",
};

const SERIES_REMOVE_DATASET_SELECTOR: SelectorSpec = SelectorSpec {
    key: "dataset",
    value: "<id|name>",
    multi: false,
    summary: "Dataset filter to disambiguate series names",
};

const AXIS_SELECTOR: SelectorSpec = SelectorSpec {
    key: "axis",
    value: "<bottom|top|left|right|x|y|all>",
    multi: false,
    summary: "Single axis or a group resolving to one axis",
};

const VIEW_SELECTOR: SelectorSpec = SelectorSpec {
    key: "view",
    value: "<id>",
    multi: false,
    summary: "Target view without moving focus",
};

const AXES_SELECTOR: SelectorSpec = SelectorSpec {
    key: "axes",
    value: "<bottom|top|left|right|x|y|all>",
    multi: true,
    summary: "Comma-separated axes",
};

const VIEW_ADD_OPTIONS: &[OptionSpec] = &[OptionSpec {
    key: "split",
    value: "<left|right|top|bottom>",
    summary: "Placement side relative to the focused view (default layout side)",
}];

const VIEW_FOCUS_SELECTORS: &[SelectorSpec] = &[PANE_SELECTOR];

const VIEW_REMOVE_OPTIONS: &[OptionSpec] = &[CONFIRM_OPTION];
const VIEW_REMOVE_SELECTORS: &[SelectorSpec] = &[VIEW_SELECTOR];

const VIEW_LIST_OPTIONS: &[OptionSpec] = &[OptionSpec {
    key: "format",
    value: "<tree|list>",
    summary: "Output format (default tree)",
}];

const LAYOUT_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        key: "split",
        value: "<left|right|top|bottom>",
        summary: "Default placement side for new views",
    },
    OptionSpec {
        key: "move",
        value: "<left|right|top|bottom>",
        summary: "Move a view relative to another view",
    },
    OptionSpec {
        key: "relative-to",
        value: "<id>",
        summary: "Anchor view for move= (default focused or nearest view)",
    },
    OptionSpec {
        key: "ratio",
        value: "<0..1>",
        summary: "Share of a view inside its parent split",
    },
];
const LAYOUT_SELECTORS: &[SelectorSpec] = &[VIEW_SELECTOR];

const VIEW_SYNC_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        key: "axes",
        value: "<x>",
        summary: "Axes propagated in the group (only x is supported)",
    },
    OptionSpec {
        key: "enabled",
        value: "<bool>",
        summary: "Create the group (true) or detach the views (false)",
    },
];

const VIEW_SYNC_SELECTORS: &[SelectorSpec] = &[SelectorSpec {
    key: "view",
    value: "<id>",
    multi: true,
    summary: "Views forming the sync group (comma-separated Multi-target)",
}];

/// The command catalog.
pub const CATALOG: [CommandSpec; 30] = [
    CommandSpec {
        name: "open",
        aliases: &["o"],
        syntax: "open <path> [key=value ...]",
        summary: "Open a local CSV dataset, visualizing only when unambiguous or mapped.",
        category: Category::DataSession,
        positionals: &[PositionalSpec {
            name: "<path>",
            required: true,
            kind: ValueKind::Path,
        }],
        options: OPEN_OPTIONS,
        selectors: OPEN_SELECTORS,
        target: TargetClass::DataAndView,
        availability: Availability::Always,
        examples: &[
            "open data/daily.csv x=time y=close",
            "open \"data/my file.csv\" delimiter=; header=false",
            "open data/table.csv",
        ],
    },
    CommandSpec {
        name: "profile-save",
        aliases: &["ps"],
        syntax: "profile-save <name>",
        summary: "Save the active parsing profile under a name.",
        category: Category::DataSession,
        positionals: &[PositionalSpec {
            name: "<name>",
            required: true,
            kind: ValueKind::Name,
        }],
        options: &[],
        selectors: &[],
        target: TargetClass::Global,
        availability: Availability::NeedsProfile,
        examples: &["profile-save btc-daily"],
    },
    CommandSpec {
        name: "profile-list",
        aliases: &["pl"],
        syntax: "profile-list",
        summary: "List saved parsing profiles.",
        category: Category::DataSession,
        positionals: &[],
        options: &[],
        selectors: &[],
        target: TargetClass::Global,
        availability: Availability::Always,
        examples: &["profile-list"],
    },
    CommandSpec {
        name: "profile-delete",
        aliases: &["pd"],
        syntax: "profile-delete <name>",
        summary: "Delete a saved parsing profile.",
        category: Category::DataSession,
        positionals: &[PositionalSpec {
            name: "<name>",
            required: true,
            kind: ValueKind::Name,
        }],
        options: &[],
        selectors: &[],
        target: TargetClass::Global,
        availability: Availability::Always,
        examples: &["profile-delete btc-daily"],
    },
    CommandSpec {
        name: "dataset-list",
        aliases: &[],
        syntax: "dataset-list",
        summary: "List session datasets with id, name, path, displayed flag and parsing profile.",
        category: Category::DataSession,
        positionals: &[],
        options: &[],
        selectors: &[],
        target: TargetClass::Global,
        availability: Availability::Always,
        examples: &["dataset-list"],
    },
    CommandSpec {
        name: "range",
        aliases: &["r"],
        syntax: "range <min> <max> [axis=<id>] [pane=<id>] [view=<id>]",
        summary: "Set a manual visible range on one axis.",
        category: Category::Viewport,
        positionals: &[
            PositionalSpec {
                name: "<min>",
                required: true,
                kind: ValueKind::Coordinate,
            },
            PositionalSpec {
                name: "<max>",
                required: true,
                kind: ValueKind::Coordinate,
            },
        ],
        options: &[],
        selectors: &[AXIS_SELECTOR, PANE_SELECTOR, VIEW_SELECTOR],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &[
            "range 0 100",
            "range 2024-01-02 2024-01-03",
            "range 0 10 axis=right view=2",
        ],
    },
    CommandSpec {
        name: "zoom",
        aliases: &["z"],
        syntax: "zoom <factor> [axis=<id>] [pane=<id>] [view=<id>]",
        summary: "Zoom one axis around its center (`> 1.0` zooms in).",
        category: Category::Viewport,
        positionals: &[PositionalSpec {
            name: "<factor>",
            required: true,
            kind: ValueKind::Number,
        }],
        options: &[],
        selectors: &[AXIS_SELECTOR, PANE_SELECTOR, VIEW_SELECTOR],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &["zoom 2", "zoom 0.5 axis=right", "zoom 2 view=2"],
    },
    CommandSpec {
        name: "pan",
        aliases: &["p"],
        syntax: "pan <dx> [dy] [axis=<id>] [pane=<id>] [view=<id>]",
        summary: "Shift the visible viewport by a logical delta.",
        category: Category::Viewport,
        positionals: &[
            PositionalSpec {
                name: "<dx>",
                required: true,
                kind: ValueKind::Coordinate,
            },
            PositionalSpec {
                name: "[dy]",
                required: false,
                kind: ValueKind::Coordinate,
            },
        ],
        options: &[],
        selectors: &[AXIS_SELECTOR, PANE_SELECTOR, VIEW_SELECTOR],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &["pan 100", "pan 1 -2 axis=left", "pan 1h view=2"],
    },
    CommandSpec {
        name: "fit",
        aliases: &[],
        syntax: "fit [axes=<list>] [pane=<id>] [view=<id>]",
        summary: "Fit the selected axes to the drawn series and make them automatic.",
        category: Category::Viewport,
        positionals: &[],
        options: &[],
        selectors: &[AXES_SELECTOR, PANE_SELECTOR, VIEW_SELECTOR],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &["fit", "fit axes=right", "fit axes=x,right view=2"],
    },
    CommandSpec {
        name: "pin",
        aliases: &[],
        syntax: "pin [axis=<id>] [pane=<id>] [view=<id>]",
        summary: "Freeze the current visible axis range as manual without refitting.",
        category: Category::Viewport,
        positionals: &[],
        options: &[],
        selectors: &[AXIS_SELECTOR, PANE_SELECTOR, VIEW_SELECTOR],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &["pin", "pin axis=right", "pin axis=x view=2"],
    },
    CommandSpec {
        name: "vline",
        aliases: &["vl"],
        syntax: "vline <x> [label=<text>] [axis=<id>] [view=<id>]",
        summary: "Place a vertical marker line at logical coordinate `x`.",
        category: Category::Annotations,
        positionals: &[PositionalSpec {
            name: "<x>",
            required: true,
            kind: ValueKind::Coordinate,
        }],
        options: &[OptionSpec {
            key: "label",
            value: "<text>",
            summary: "Annotation label",
        }],
        selectors: &[AXIS_SELECTOR, VIEW_SELECTOR],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &["vline 42", "vline 10 label=\"entry\" view=2"],
    },
    CommandSpec {
        name: "hline",
        aliases: &["hl"],
        syntax: "hline <y> [label=<text>] [axis=<id>] [pane=<id>] [view=<id>]",
        summary: "Place a horizontal marker line at logical coordinate `y`.",
        category: Category::Annotations,
        positionals: &[PositionalSpec {
            name: "<y>",
            required: true,
            kind: ValueKind::Number,
        }],
        options: &[OptionSpec {
            key: "label",
            value: "<text>",
            summary: "Annotation label",
        }],
        selectors: &[AXIS_SELECTOR, PANE_SELECTOR, VIEW_SELECTOR],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &[
            "hline 100",
            "hline 3 axis=left label=\"support\"",
            "hline 1000 pane=2",
        ],
    },
    CommandSpec {
        name: "zone",
        aliases: &["zn"],
        syntax: "zone <x1> <x2> [label=<text>] [axis=<id>] [view=<id>]",
        summary: "Highlight a logical X interval `[x1, x2]`.",
        category: Category::Annotations,
        positionals: &[
            PositionalSpec {
                name: "<x1>",
                required: true,
                kind: ValueKind::Coordinate,
            },
            PositionalSpec {
                name: "<x2>",
                required: true,
                kind: ValueKind::Coordinate,
            },
        ],
        options: &[OptionSpec {
            key: "label",
            value: "<text>",
            summary: "Annotation label",
        }],
        selectors: &[AXIS_SELECTOR, VIEW_SELECTOR],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &["zone 1 2", "zone 2024-01-02 2024-01-03 label=\"band\""],
    },
    CommandSpec {
        name: "clear-annotations",
        aliases: &["ca"],
        syntax: "clear-annotations [view=<id>] [pane=<id>] [confirm=true]",
        summary: "Remove user annotations from the target view or pane.",
        category: Category::Annotations,
        positionals: &[],
        options: &[CONFIRM_OPTION],
        selectors: &[PANE_SELECTOR, VIEW_SELECTOR],
        target: TargetClass::Targeted,
        availability: Availability::NeedsAnnotations,
        examples: &[
            "clear-annotations confirm=true",
            "clear-annotations view=2 confirm=true",
            "clear-annotations pane=2 confirm=true",
        ],
    },
    CommandSpec {
        name: "view-style",
        aliases: &[],
        syntax: "view-style [axes=<list>] [pane=<id>] [view=<id>] [key=value ...]",
        summary: "Set view chrome: axes, axis lines, grid, overlay and pane ratios.",
        category: Category::ViewsLayout,
        positionals: &[],
        options: VIEW_STYLE_OPTIONS,
        selectors: VIEW_STYLE_SELECTORS,
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &[
            "view-style grid=false",
            "view-style overlay-ratio=0.3",
            "view-style pane=2 ratio=0.25",
        ],
    },
    CommandSpec {
        name: "cursor",
        aliases: &[],
        syntax: "cursor [lines=<off|cross|horizontal|vertical>] [labels=<bool>] [highlight=<bool>] [icon=<cross|arrow>] [magnet=<bool>] [magnet-radius=<px>] [view=<id>]",
        summary: "Set per-view cursor lines, labels, Plot highlight, icon, magnet and radius.",
        category: Category::ViewsLayout,
        positionals: &[],
        options: CURSOR_OPTIONS,
        selectors: &[VIEW_SELECTOR],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &[
            "cursor lines=cross",
            "cursor lines=cross magnet=true",
            "cursor highlight=false",
        ],
    },
    CommandSpec {
        name: "series-style",
        aliases: &[],
        syntax: "series-style [series=<list>] [pane=<id>] [view=<id>] [key=value ...]",
        summary: "Set presentation of existing series, including OHLC volume mode.",
        category: Category::Series,
        positionals: &[],
        options: SERIES_STYLE_OPTIONS,
        selectors: SERIES_STYLE_SELECTORS,
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &[
            "series-style mark=bars",
            "series-style series=1,2 mark=bars stack=total",
            "series-style series=ohlc volume=pane",
        ],
    },
    CommandSpec {
        name: "series-add",
        aliases: &[],
        syntax: "series-add [view=<id>] dataset=<id|name> [mapping ...]",
        summary: "Add series from a registered dataset to a view without rereading the file.",
        category: Category::Series,
        positionals: &[],
        options: SERIES_ADD_OPTIONS,
        selectors: SERIES_ADD_SELECTORS,
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &[
            "series-add dataset=1 x=time y=close",
            "series-add dataset=1 x=time y=open,high",
            "series-add view=2 dataset=daily ohlc=open,high,low,close",
        ],
    },
    CommandSpec {
        name: "series-remove",
        aliases: &[],
        syntax: "series-remove [view=<id>] series=<list> [dataset=<ref>]",
        summary: "Remove existing series from the target view.",
        category: Category::Series,
        positionals: &[],
        options: &[],
        selectors: &[
            VIEW_SELECTOR,
            SERIES_SELECTOR,
            SERIES_REMOVE_DATASET_SELECTOR,
        ],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &[
            "series-remove series=close",
            "series-remove view=2 series=1,2 dataset=daily",
        ],
    },
    CommandSpec {
        name: "series-list",
        aliases: &[],
        syntax: "series-list [view=<id>]",
        summary: "List series on the target view, including hidden series.",
        category: Category::Series,
        positionals: &[],
        options: &[],
        selectors: &[VIEW_SELECTOR],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &["series-list", "series-list view=2"],
    },
    CommandSpec {
        name: "view-add",
        aliases: &[],
        syntax: "view-add [split=<left|right|top|bottom>]",
        summary: "Add an empty universal focused view without touching files or datasets.",
        category: Category::ViewsLayout,
        positionals: &[],
        options: VIEW_ADD_OPTIONS,
        selectors: &[],
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &["view-add", "view-add split=bottom"],
    },
    CommandSpec {
        name: "view-focus",
        aliases: &[],
        syntax: "view-focus <id> [pane=<id>]",
        summary: "Activate a view by id and move the structural focus path.",
        category: Category::ViewsLayout,
        positionals: &[PositionalSpec {
            name: "<id>",
            required: true,
            kind: ValueKind::Name,
        }],
        options: &[],
        selectors: VIEW_FOCUS_SELECTORS,
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &["view-focus 1", "view-focus 2 pane=1"],
    },
    CommandSpec {
        name: "view-remove",
        aliases: &[],
        syntax: "view-remove [view=<id>] [confirm=true]",
        summary: "Remove a view, its series and annotations (destructive).",
        category: Category::ViewsLayout,
        positionals: &[],
        options: VIEW_REMOVE_OPTIONS,
        selectors: VIEW_REMOVE_SELECTORS,
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &[
            "view-remove confirm=true",
            "view-remove view=2 confirm=true",
        ],
    },
    CommandSpec {
        name: "view-list",
        aliases: &[],
        syntax: "view-list [format=<tree|list>]",
        summary: "Show the view layout tree or flat list with focus and dataset.",
        category: Category::ViewsLayout,
        positionals: &[],
        options: VIEW_LIST_OPTIONS,
        selectors: &[],
        target: TargetClass::Global,
        availability: Availability::Always,
        examples: &["view-list", "view-list format=list"],
    },
    CommandSpec {
        name: "layout",
        aliases: &[],
        syntax: "layout [split=<side> | [view=<id>] move=<side> [relative-to=<id>] | [view=<id>] ratio=<0..1>]",
        summary: "Set the default placement side or edit the view layout tree.",
        category: Category::ViewsLayout,
        positionals: &[],
        options: LAYOUT_OPTIONS,
        selectors: LAYOUT_SELECTORS,
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &[
            "layout split=bottom",
            "layout view=2 move=right relative-to=1",
            "layout view=2 ratio=0.4",
        ],
    },
    CommandSpec {
        name: "view-sync",
        aliases: &[],
        syntax: "view-sync view=<id>[,<id>...] [axes=x] [enabled=true|false]",
        summary: "Create or clear an explicit X synchronization group for views.",
        category: Category::ViewsLayout,
        positionals: &[],
        options: VIEW_SYNC_OPTIONS,
        selectors: VIEW_SYNC_SELECTORS,
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &[
            "view-sync view=1,2",
            "view-sync view=1,2,3 axes=x",
            "view-sync view=2 enabled=false",
        ],
    },
    CommandSpec {
        name: "status",
        aliases: &["info"],
        syntax: "status",
        summary: "Report datasets, focus, axis, point count, viewport and annotations.",
        category: Category::Control,
        positionals: &[],
        options: &[],
        selectors: &[],
        target: TargetClass::Global,
        availability: Availability::Always,
        examples: &["status"],
    },
    CommandSpec {
        name: "table",
        aliases: &["t"],
        syntax: "table [view=<id>] [dataset=<ref>] [key=value ...]",
        summary: "Configure a table view: dataset, row numbers, column gap, hidden columns and search.",
        category: Category::DataSession,
        positionals: &[],
        options: TABLE_OPTIONS,
        selectors: TABLE_SELECTORS,
        target: TargetClass::Targeted,
        availability: Availability::Always,
        examples: &[
            "table dataset=2",
            "table view=2 dataset=daily hide=open numbers=false",
            "table pad=3 search=open",
        ],
    },
    CommandSpec {
        name: "help",
        aliases: &["?"],
        syntax: "help [command]",
        summary: "List available commands or show one command in detail.",
        category: Category::Control,
        positionals: &[PositionalSpec {
            name: "command",
            required: false,
            kind: ValueKind::Name,
        }],
        options: &[],
        selectors: &[],
        target: TargetClass::Global,
        availability: Availability::Always,
        examples: &["help", "help open"],
    },
    CommandSpec {
        name: "quit",
        aliases: &["q"],
        syntax: "quit",
        summary: "Exit the application or terminate stdin batch execution.",
        category: Category::Control,
        positionals: &[],
        options: &[],
        selectors: &[],
        target: TargetClass::Global,
        availability: Availability::Always,
        examples: &["quit"],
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

const CATEGORY_ORDER: [Category; 6] = [
    Category::DataSession,
    Category::Viewport,
    Category::Annotations,
    Category::Series,
    Category::ViewsLayout,
    Category::Control,
];

/// Renders the whole catalog as category sections with aligned columns.
pub(super) fn help_catalog_message(commands: &[&'static CommandSpec]) -> String {
    let width = commands
        .iter()
        .map(|spec| spec.name.len())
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
            text.push_str(spec.name);
            for _ in 0..width.saturating_sub(spec.name.len()) + 2 {
                text.push(' ');
            }
            text.push_str(spec.summary.lines().next().unwrap_or(spec.summary));
        }
    }
    text
}

/// Renders one catalog entry with generated positional/option/selector,
/// example, alias and category blocks.
pub(super) fn help_detail_message(spec: &CommandSpec) -> String {
    let mut text = String::from(spec.syntax);
    text.push_str("\n  ");
    text.push_str(spec.summary);
    if !spec.positionals.is_empty() {
        text.push_str("\n  positionals:");
        for positional in spec.positionals {
            let requirement = if positional.required {
                "required"
            } else {
                "optional"
            };
            text.push_str(&format!(
                "\n    {} ({requirement}, {})",
                positional.name,
                positional.kind.label()
            ));
        }
    }
    if !spec.options.is_empty() {
        text.push_str("\n  options:");
        for option in spec.options {
            text.push_str(&format!(
                "\n    {}={} - {}",
                option.key, option.value, option.summary
            ));
        }
    }
    if !spec.selectors.is_empty() {
        text.push_str("\n  selectors:");
        for selector in spec.selectors {
            let multi = if selector.multi {
                " (multi-target)"
            } else {
                ""
            };
            text.push_str(&format!(
                "\n    {}={} - {}{multi}",
                selector.key, selector.value, selector.summary
            ));
        }
    }
    if !spec.examples.is_empty() {
        text.push_str("\n  examples:");
        for example in spec.examples {
            text.push_str(&format!("\n    {example}"));
        }
    }
    if !spec.aliases.is_empty() {
        text.push_str("\n  aliases: ");
        text.push_str(&spec.aliases.join(", "));
    }
    text.push_str("\n  category: ");
    text.push_str(spec.category.label());
    text
}
