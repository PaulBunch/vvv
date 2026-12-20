// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! View-family commands: lifecycle, layout, listing and explicit X sync.

use crate::clamp::adjusted_message;
use crate::focus::{PaneId, ViewId};
use crate::layout::{LayoutAnchor, LayoutError};
use crate::state::SplitSide;
use crate::{
    CoreState, LayoutNode, LayoutRect, MIN_VIEW_HEIGHT_CSS, MIN_VIEW_WIDTH_CSS, Orientation,
    SyncScope, VIEW_SEPARATOR_CSS,
};

use super::options::{
    ensure_confirmed, ensure_max_positional, ensure_options, parse_option_bool, parse_ratio,
    required_arg, split_strict_list,
};
use super::syntax::{
    Command, CommandError, CommandOutput, Effects, Payload, ViewListEntry, ViewListReport,
};

impl CoreState {
    /// Creates an empty universal focused view.
    pub(super) fn command_view_open(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_max_positional(command, 0)?;
        ensure_options(command, &["split"])?;
        let side = match command.options.get("split") {
            None => self.layout,
            Some(value) => SplitSide::from_token(value).ok_or_else(|| {
                CommandError::execution(format!(
                    "view-open: unknown split `{value}`; expected left, right, top or bottom"
                ))
            })?,
        };
        let view = self.create_placed_view(crate::ViewKind::Empty, side);
        Ok(CommandOutput::new(format!("created empty view {view}")))
    }

    /// Activates a view by positional id and optionally selects its chart pane.
    pub(super) fn command_view_focus(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_max_positional(command, 1)?;
        ensure_options(command, &["pane"])?;
        let raw = required_arg(command, 0, "<id>")?;
        let view = ViewId::parse(raw)
            .map_err(|error| CommandError::execution(format!("view-focus: {error}")))?;
        if self.view_kind_for(view).is_none() {
            return Err(CommandError::execution(format!(
                "view-focus: unknown view `{view}`"
            )));
        }
        let pane = match command.options.get("pane") {
            None => None,
            Some(raw) => {
                let pane = PaneId::parse(raw)
                    .map_err(|error| CommandError::execution(format!("view-focus: {error}")))?;
                if !self.view_is_ohlc(view) {
                    return Err(CommandError::execution(
                        "view-focus: pane= is only available on OHLC views",
                    ));
                }
                if !self.view_panes(view).contains(&pane) {
                    return Err(CommandError::execution(format!(
                        "view-focus: pane {pane} is not available on view {view}"
                    )));
                }
                Some(pane)
            }
        };
        self.activate_view(view)
            .map_err(|error| CommandError::execution(format!("view-focus: {error}")))?;
        if let Some(pane) = pane {
            self.set_view_active_pane(view, Some(pane))
                .map_err(|error| CommandError::execution(format!("view-focus: {error}")))?;
        }
        let message = match pane {
            Some(pane) => format!("focused view {view} pane {pane}"),
            None => format!("focused view {view}"),
        };
        Ok(CommandOutput::new(message))
    }

    /// Closes a view, its series and annotations under the shared confirm policy.
    pub(super) fn command_view_close(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_max_positional(command, 0)?;
        ensure_options(command, &["view", "confirm"])?;
        let view = self.target_view(command)?;
        ensure_confirmed(command)?;
        let focused = self.focus_path().view == Some(view);
        self.close_view(view)
            .map_err(|error| CommandError::execution(format!("view-close: {error}")))?;
        let mut message = format!("closed view {view}");
        if focused {
            match self.focus_path().view {
                Some(next) => message.push_str(&format!("; focused view {next}")),
                None => message.push_str("; no focused view"),
            }
        }
        Ok(CommandOutput::new(message))
    }

    /// Lists all views as a layout tree or flat list without changing focus or state.
    pub(super) fn command_view_list(
        &self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_max_positional(command, 0)?;
        ensure_options(command, &["format"])?;
        let format = parse_list_format(command)?;
        let focused = self.focus_path().view;
        let views: Vec<ViewListEntry> = self
            .view_ids()
            .enumerate()
            .map(|(index, id)| {
                let content = self.content(id);
                let dataset = content.and_then(|content| {
                    content
                        .series
                        .first()
                        .map(|series| series.dataset)
                        .or_else(|| content.table.as_ref().map(|table| table.dataset))
                });
                let dataset_name = dataset.and_then(|dataset_id| {
                    self.dataset(dataset_id)
                        .map(|entry| entry.name().to_string())
                });
                ViewListEntry {
                    id,
                    kind: self.view_kind_for(id).unwrap_or_default(),
                    focused: focused == Some(id),
                    branch: self.view_branch_for(id),
                    dataset,
                    dataset_name,
                    series: content.map_or(0, |content| content.series.len()),
                    position: index + 1,
                    ratio: self.view_ratio_for(id),
                }
            })
            .collect();
        let message = if views.is_empty() {
            "no views".to_string()
        } else {
            match format {
                ViewListFormat::Tree => {
                    let root = self.layout_tree().root().ok_or_else(|| {
                        CommandError::execution("view-list: layout tree is unavailable")
                    })?;
                    render_view_tree(root, &views)?
                }
                ViewListFormat::List => render_view_list(&views),
            }
        };
        let tree = self.layout_tree();
        let root_branch = tree.root_branch();
        let layout = (!tree.is_empty()).then(|| tree.clone());
        Ok(CommandOutput {
            message,
            payload: Some(Payload::ViewList(ViewListReport {
                views,
                root_branch,
                layout,
            })),
            effects: Effects::default(),
        })
    }

    /// Sets the default placement side or edits the view layout tree.
    pub(super) fn command_layout(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_max_positional(command, 0)?;
        ensure_options(command, &["split", "move", "relative-to", "ratio", "view"])?;
        let has_split = command.options.contains_key("split");
        let has_move = command.options.contains_key("move");
        let has_ratio = command.options.contains_key("ratio");
        let has_relative = command.options.contains_key("relative-to");
        let has_view = command.options.contains_key("view");

        if has_move && has_ratio {
            return Err(CommandError::execution(
                "layout: move= cannot be combined with ratio=",
            ));
        }
        if has_relative && !has_move {
            return Err(CommandError::execution(
                "layout: relative-to= requires move=",
            ));
        }
        if has_split && (has_move || has_ratio || has_relative || has_view) {
            return Err(CommandError::execution(
                "layout: split= cannot be combined with move=, ratio= or view=",
            ));
        }
        if has_move {
            let side = SplitSide::from_token(
                command
                    .options
                    .get("move")
                    .map(String::as_str)
                    .unwrap_or(""),
            )
            .ok_or_else(|| {
                CommandError::execution("layout: move must be left, right, top or bottom")
            })?;
            let view = self.target_view(command)?;
            let relative = match command.options.get("relative-to") {
                None => None,
                Some(raw) => {
                    let anchor = LayoutAnchor::parse(raw).ok_or_else(|| {
                        CommandError::execution(
                            "layout: relative-to must be a view id, b<id> or root",
                        )
                    })?;
                    match anchor {
                        LayoutAnchor::View(id) => {
                            if self.view_kind_for(id).is_none() {
                                return Err(CommandError::execution(format!(
                                    "layout: {}",
                                    LayoutError::UnknownView(id)
                                )));
                            }
                            if id == view {
                                return Err(CommandError::execution(format!(
                                    "layout: {}",
                                    LayoutError::SameView
                                )));
                            }
                        }
                        LayoutAnchor::Branch(branch) => {
                            if !self.layout_tree().contains_branch(branch) {
                                return Err(CommandError::execution(format!(
                                    "layout: {}",
                                    LayoutError::UnknownBranch(branch)
                                )));
                            }
                        }
                        LayoutAnchor::Root => {
                            if self.layout_tree().root_branch().is_none() {
                                return Err(CommandError::execution(format!(
                                    "layout: {}",
                                    LayoutError::NoRootBranch
                                )));
                            }
                        }
                    }
                    Some(anchor)
                }
            };
            let anchor_label = match relative {
                Some(LayoutAnchor::View(anchor)) => Some(format!("view {anchor}")),
                Some(LayoutAnchor::Branch(branch)) => Some(format!("branch b{branch}")),
                Some(LayoutAnchor::Root) => self
                    .layout_tree()
                    .root_branch()
                    .map(|branch| format!("root (branch b{branch})")),
                None => None,
            };
            self.move_view_relative(view, side, relative)
                .map_err(|error| CommandError::execution(format!("layout: {error}")))?;
            return Ok(CommandOutput::new(match anchor_label {
                Some(anchor) => format!("layout: moved view {view} {} of {anchor}", side.as_str()),
                None => format!("layout: moved view {view} {}", side.as_str()),
            }));
        }
        if has_ratio {
            let raw = command
                .options
                .get("ratio")
                .map(String::as_str)
                .unwrap_or("");
            let ratio = parse_ratio("layout", "ratio", raw)?;
            let view = self.target_view(command)?;
            if self.view_ratio_for(view).is_none() {
                return Err(CommandError::execution(format!(
                    "layout: view {view} has no parent split"
                )));
            }
            let (applied, orientation) = match self.layout_area_css() {
                Some((width, height)) => {
                    let area = LayoutRect {
                        x: 0.0,
                        y: 0.0,
                        width,
                        height,
                    };
                    match self
                        .layout_tree()
                        .clamp_view_ratio(view, ratio, area, VIEW_SEPARATOR_CSS)
                    {
                        Some((applied, orientation)) => (applied, Some(orientation)),
                        None => (ratio, None),
                    }
                }
                None => (ratio, None),
            };
            self.set_view_ratio(view, applied)
                .map_err(|error| CommandError::execution(format!("layout: {error}")))?;
            let message = match orientation {
                Some(orientation) => {
                    let (axis, min_px) = match orientation {
                        Orientation::Horizontal => ("width", MIN_VIEW_WIDTH_CSS),
                        Orientation::Vertical => ("height", MIN_VIEW_HEIGHT_CSS),
                    };
                    adjusted_message(
                        "ratio",
                        applied,
                        ratio,
                        &format!("minimum view {axis} {min_px} px"),
                    )
                }
                None => format!("ratio {applied}"),
            };
            return Ok(CommandOutput::new(format!("layout: view {view} {message}")));
        }
        if has_view {
            return Err(CommandError::execution(
                "layout: view= requires move= or ratio=",
            ));
        }
        let side = match command.options.get("split") {
            Some(value) => SplitSide::from_token(value).ok_or_else(|| {
                CommandError::execution(format!(
                    "layout: unknown split `{value}`; expected left, right, top or bottom"
                ))
            })?,
            None => SplitSide::default(),
        };
        self.layout = side;
        self.layout_revision = self.layout_revision.wrapping_add(1);
        Ok(CommandOutput::new(format!("layout: {}", side.as_str())))
    }

    /// Creates or clears an explicit X synchronization group.
    ///
    /// All selectors, compatibility checks and group changes are validated
    /// before any group is modified; `view=` never moves focus.
    pub(super) fn command_view_sync(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_max_positional(command, 0)?;
        ensure_options(command, &["view", "axes", "enabled"])?;
        let raw_views = command
            .options
            .get("view")
            .ok_or_else(|| CommandError::execution("view-sync: missing view=<id>[,<id>...]"))?;
        let tokens = split_strict_list("view-sync", "view", raw_views)?;
        let mut views = Vec::with_capacity(tokens.len());
        for token in tokens {
            let view = ViewId::parse(&token).map_err(|_| {
                CommandError::execution(format!("view-sync: invalid view id `{token}`"))
            })?;
            if !views.contains(&view) {
                views.push(view);
            }
        }
        for &view in &views {
            if self.view_data_for(view).is_none() {
                return Err(CommandError::execution(format!(
                    "view-sync: unknown view `{view}`"
                )));
            }
            self.ensure_graphical_view("view-sync", view)?;
        }
        let scope = parse_sync_axes(command.options.get("axes").map(String::as_str))?;
        let enabled = match command.options.get("enabled") {
            Some(value) => parse_option_bool("view-sync", "enabled", value)?,
            None => true,
        };
        let list = views
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        if enabled {
            if views.len() < 2 {
                return Err(CommandError::execution(
                    "view-sync: enabled=true needs at least two distinct views",
                ));
            }
            self.validate_sync_views(&views)
                .map_err(|reason| CommandError::execution(format!("view-sync: {reason}")))?;
            self.sync_enable_views(&views, scope);
            Ok(CommandOutput::new(format!(
                "sync group {list} axes={}",
                scope.axes_label()
            )))
        } else {
            self.sync_disable_views(&views);
            Ok(CommandOutput::new(format!("sync disabled for {list}")))
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewListFormat {
    Tree,
    List,
}

fn parse_list_format(command: &Command) -> Result<ViewListFormat, CommandError> {
    match command.options.get("format") {
        None => Ok(ViewListFormat::Tree),
        Some(raw) => match raw.to_ascii_lowercase().as_str() {
            "tree" => Ok(ViewListFormat::Tree),
            "list" => Ok(ViewListFormat::List),
            _ => Err(CommandError::execution(format!(
                "view-list: unknown format `{raw}`; expected tree or list"
            ))),
        },
    }
}

fn dataset_label(entry: &ViewListEntry) -> String {
    match (entry.dataset, &entry.dataset_name) {
        (Some(id), Some(name)) => format!("{id}:{name}"),
        (Some(id), None) => id.to_string(),
        (None, _) => "<none>".to_string(),
    }
}

fn render_view_list(views: &[ViewListEntry]) -> String {
    views
        .iter()
        .map(|entry| {
            let branch = entry
                .branch
                .map_or_else(|| "-".to_string(), |branch| format!("b{branch}"));
            let ratio = entry
                .ratio
                .map_or_else(|| "-".to_string(), |ratio| ratio.to_string());
            format!(
                "id={} type={} focused={} branch={} dataset={} series={} position={} ratio={}",
                entry.id,
                entry.kind.as_str(),
                entry.focused,
                branch,
                dataset_label(entry),
                entry.series,
                entry.position,
                ratio
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn render_view_tree(root: &LayoutNode, views: &[ViewListEntry]) -> Result<String, CommandError> {
    let mut lines = Vec::new();
    write_layout_node(root, "", None, views, &mut lines)?;
    Ok(lines.join("\n"))
}

fn write_layout_node(
    node: &LayoutNode,
    prefix: &str,
    connector: Option<&str>,
    views: &[ViewListEntry],
    lines: &mut Vec<String>,
) -> Result<(), CommandError> {
    let connector = connector.unwrap_or("");
    match node {
        LayoutNode::Leaf { view } => {
            let entry = views
                .iter()
                .find(|entry| entry.id == *view)
                .ok_or_else(|| {
                    CommandError::execution(format!(
                        "view-list: view {view} is missing from the layout"
                    ))
                })?;
            let focus = if entry.focused { " (focused)" } else { "" };
            lines.push(format!(
                "{prefix}{connector}v:{} {} dataset={} series={}{focus}",
                entry.id,
                entry.kind.as_str(),
                dataset_label(entry),
                entry.series,
            ));
        }
        LayoutNode::Split {
            branch,
            orientation,
            ratio,
            first,
            second,
        } => {
            let orientation = match orientation {
                Orientation::Horizontal => "horizontal",
                Orientation::Vertical => "vertical",
            };
            let header = format!("b:{branch} {orientation} ratio={ratio}");
            if connector.is_empty() {
                lines.push("layout:".to_string());
                lines.push(header);
            } else {
                lines.push(format!("{prefix}{connector}{header}"));
            }
            let child_prefix = if connector.is_empty() {
                String::new()
            } else if connector.starts_with('└') {
                format!("{prefix}    ")
            } else {
                format!("{prefix}│   ")
            };
            write_layout_node(first, &child_prefix, Some("├── "), views, lines)?;
            write_layout_node(second, &child_prefix, Some("└── "), views, lines)?;
        }
    }
    Ok(())
}

fn parse_sync_axes(value: Option<&str>) -> Result<SyncScope, CommandError> {
    let Some(value) = value else {
        return Ok(SyncScope::x_axis());
    };
    let tokens = split_strict_list("view-sync", "axes", value)?;
    for token in tokens {
        match token.to_ascii_lowercase().as_str() {
            "x" => {}
            "left" | "right" | "y" | "all" => {
                return Err(CommandError::execution(
                    "view-sync: value-axis synchronization is not supported yet; only axes=x is supported",
                ));
            }
            other => {
                return Err(CommandError::execution(format!(
                    "view-sync: unsupported axes `{other}`; only axes=x is supported"
                )));
            }
        }
    }
    Ok(SyncScope::x_axis())
}
