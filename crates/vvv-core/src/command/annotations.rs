// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Logical-coordinate annotation commands.

use crate::{Annotation, CoreState, ViewAxis, YAxis};

use super::options::{
    axis_option, ensure_options, label_option, number_arg, ohlc_left_axis_error, required_arg,
};
use super::syntax::{Command, CommandError, CommandOutput, Effects};

impl CoreState {
    pub(super) fn command_vline(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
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

    pub(super) fn command_hline(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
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

    pub(super) fn command_zone(
        &mut self,
        command: &Command,
    ) -> Result<CommandOutput, CommandError> {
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

    pub(super) fn command_clear_annotations(&mut self) -> Result<CommandOutput, CommandError> {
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
}
