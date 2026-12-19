// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

use crate::focus::PaneId;
use crate::{MIN_PANE_HEIGHT_CSS, PANE_SEPARATOR_CSS};

/// Minimum fraction of the pane area one pane may occupy, when the host has
/// reported the rendered pane area. Matches the vendor drag clamp.
pub(super) fn min_pane_fraction(panes: usize, area_css: Option<f32>) -> Option<f32> {
    if panes <= 1 {
        return None;
    }
    let area = area_css.filter(|value| value.is_finite() && *value > 0.0)?;
    let available = area - PANE_SEPARATOR_CSS * (panes - 1) as f32;
    if available <= 0.0 {
        return None;
    }
    let min = MIN_PANE_HEIGHT_CSS / available;
    (min * panes as f32 <= 1.0).then_some(min)
}

fn ceil_thousandth(value: f32) -> f32 {
    (value * 1000.0).ceil() / 1000.0
}

fn floor_thousandth(value: f32) -> f32 {
    (value * 1000.0).floor() / 1000.0
}

pub(super) fn clamp_aux_height(
    requested: f32,
    pane: PaneId,
    heights: &[(PaneId, f32)],
    min: Option<f32>,
) -> f32 {
    let Some(min) = min else {
        return requested;
    };
    let others: f32 = heights
        .iter()
        .filter(|(id, _)| *id != pane)
        .map(|(_, height)| *height)
        .sum();
    let upper = 1.0 - others - min;
    if upper < min {
        return requested;
    }
    if requested < min {
        ceil_thousandth(min).min(upper)
    } else if requested > upper {
        floor_thousandth(upper).max(min)
    } else {
        requested
    }
}

pub(super) fn clamp_primary_height(requested: f32, panes: usize, min: Option<f32>) -> f32 {
    let Some(min) = min else {
        return requested;
    };
    let lower = ceil_thousandth(min);
    let upper = floor_thousandth(1.0 - (panes - 1) as f32 * min);
    if lower > upper {
        return requested;
    }
    requested.clamp(lower, upper)
}

/// Splits `remaining` among auxiliary panes keeping their proportions, while
/// giving every pane at least `min` when the host height is known.
pub(super) fn distribute_aux_heights(
    current: &[f32],
    remaining: f32,
    min: Option<f32>,
) -> Vec<f32> {
    let count = current.len();
    if count == 0 {
        return Vec::new();
    }
    let min = min.unwrap_or(0.0);
    let mut values = current.to_vec();
    let mut fixed = vec![false; count];
    loop {
        let fixed_count = fixed.iter().filter(|&&is_fixed| is_fixed).count();
        let free_budget = remaining - fixed_count as f32 * min;
        let free: Vec<usize> = (0..count).filter(|&i| !fixed[i]).collect();
        if free.is_empty() {
            break;
        }
        let sum: f32 = free.iter().map(|&i| current[i]).sum();
        let mut violations = Vec::new();
        for &i in &free {
            let share = if sum > 0.0 {
                current[i] / sum
            } else {
                1.0 / free.len() as f32
            };
            let value = free_budget * share;
            if value < min {
                violations.push(i);
            }
            values[i] = value;
        }
        if violations.is_empty() {
            break;
        }
        for i in violations {
            fixed[i] = true;
            values[i] = min;
        }
    }
    values
}

pub(super) fn height_message(applied: f32, requested: f32) -> String {
    if (applied - requested).abs() <= f32::EPSILON {
        format!("height {applied}")
    } else {
        format!(
            "height {applied} (requested {requested}; minimum pane height {MIN_PANE_HEIGHT_CSS} px)"
        )
    }
}
