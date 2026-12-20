// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Logical-coordinate annotation commands.

use crate::focus::PRIMARY_PANE;
use crate::{Annotation, CoreState, YAxis};

use super::options::{
    ensure_confirmed, ensure_max_positional, ensure_options, horizontal_axis_option, label_option,
    number_arg, required_arg, value_axis_option,
};
use super::syntax::{Command, CommandError, CommandOutput, Effects};

impl CoreState {
    pub(super) fn command_vline(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["label", "axis", "view"])?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("vline", view)?;
        ensure_max_positional(command, 1)?;
        let x_raw = required_arg(command, 0, "<x>")?;
        let x = self.parse_x_coordinate_on(view, "vline", x_raw, "<x>")?;
        let _axis = horizontal_axis_option(command)?;
        let anchor = self.anchor_x_on(view, x);
        if let Some(content) = self.content_mut(view) {
            content.annotations.push(Annotation::VerticalLine {
                x: anchor,
                label: label_option(command),
            });
        }
        self.touch_annotations();
        Ok(CommandOutput::with_effects(
            format!("vertical line at {}", self.format_x_on(view, x)),
            Effects {
                annotations_dirty: true,
                ..Effects::default()
            },
        ))
    }

    pub(super) fn command_hline(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["label", "axis", "pane", "view"])?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("hline", view)?;
        let on_ohlc = self.view_is_ohlc(view);
        ensure_max_positional(command, 1)?;
        let y = number_arg(command, 0, "<y>")?;
        let axis = match command.options.get("axis") {
            Some(_) => value_axis_option(command, on_ohlc)?,
            None if on_ohlc => YAxis::Right,
            None => {
                // On an X-Y view without an explicit axis, follow the only
                // value axis its visible series use; mixed or empty data keeps
                // the documented right default.
                let used = |side: YAxis| {
                    self.content(view).is_some_and(|content| {
                        content.data.series.iter().any(|named| {
                            named.presentation.visible && named.presentation.y_axis == side
                        })
                    })
                };
                if used(YAxis::Left) && !used(YAxis::Right) {
                    YAxis::Left
                } else {
                    YAxis::Right
                }
            }
        };
        let pane = match self.target_pane(command, view)? {
            Some(pane) => Some(pane),
            None if on_ohlc => {
                let panes = self.view_panes(view);
                let active = self
                    .focus
                    .active_pane_for(view)
                    .filter(|pane| panes.contains(pane));
                Some(active.unwrap_or(PRIMARY_PANE))
            }
            None => None,
        };
        if let Some(content) = self.content_mut(view) {
            content.annotations.push(Annotation::HorizontalLine {
                y,
                axis,
                label: label_option(command),
                pane,
            });
        }
        let location = match pane {
            Some(pane) if pane != PRIMARY_PANE => format!(" on {axis} pane {pane}"),
            _ => format!(" on {axis}"),
        };
        self.touch_annotations();
        Ok(CommandOutput::with_effects(
            format!("horizontal line at {y}{location}"),
            Effects {
                annotations_dirty: true,
                ..Effects::default()
            },
        ))
    }

    pub(super) fn command_zone(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["label", "axis", "view"])?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("zone", view)?;
        ensure_max_positional(command, 2)?;
        let x1_raw = required_arg(command, 0, "<x1>")?;
        let x2_raw = required_arg(command, 1, "<x2>")?;
        let x1 = self.parse_x_coordinate_on(view, "zone", x1_raw, "<x1>")?;
        let x2 = self.parse_x_coordinate_on(view, "zone", x2_raw, "<x2>")?;
        if x1 >= x2 {
            return Err(CommandError::execution("zone: <x1> must be less than <x2>"));
        }
        let _axis = horizontal_axis_option(command)?;
        let anchor1 = self.anchor_x_on(view, x1);
        let anchor2 = self.anchor_x_on(view, x2);
        if let Some(content) = self.content_mut(view) {
            content.annotations.push(Annotation::Zone {
                x1: anchor1,
                x2: anchor2,
                label: label_option(command),
            });
        }
        self.touch_annotations();
        Ok(CommandOutput::with_effects(
            format!(
                "zone [{}, {}]",
                self.format_x_on(view, x1),
                self.format_x_on(view, x2)
            ),
            Effects {
                annotations_dirty: true,
                ..Effects::default()
            },
        ))
    }

    pub(super) fn command_clear_annotations(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
        ensure_options(command, &["view", "pane", "confirm"])?;
        ensure_max_positional(command, 0)?;
        let view = self.target_view(command)?;
        self.ensure_graphical_view("clear-annotations", view)?;
        let pane = self.target_pane(command, view)?;
        let matches = |annotation: &Annotation| match annotation {
            Annotation::HorizontalLine { pane: target, .. } => {
                pane.is_none_or(|pane| target.unwrap_or(PRIMARY_PANE) == pane)
            }
            _ => pane.is_none(),
        };
        if !self.view_annotations_for(view).iter().any(matches) {
            let detail = match pane {
                Some(pane) => format!("no annotations to clear on pane {pane}"),
                None => "no annotations to clear".to_string(),
            };
            return Err(CommandError::execution(format!(
                "{}: {detail}",
                command.name
            )));
        }
        ensure_confirmed(command)?;
        if let Some(content) = self.content_mut(view) {
            content
                .annotations
                .retain(|annotation| !matches(annotation));
        }
        self.touch_annotations();
        let message = match pane {
            Some(pane) => format!("annotations cleared on pane {pane}"),
            None => "annotations cleared".to_string(),
        };
        Ok(CommandOutput::with_effects(
            message,
            Effects {
                annotations_dirty: true,
                ..Effects::default()
            },
        ))
    }
}
