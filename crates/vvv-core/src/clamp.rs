// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Shared fraction clamping for pane heights and view layout shares.
//!
//! Commands validate the fraction itself; when the GUI reports the rendered
//! pixel extent, these helpers convert pixel minimums to share bounds and
//! report the adjusted value.

/// Whether `value` is a finite share strictly inside `(0, 1)`.
#[must_use]
pub(crate) fn valid_share(value: f32) -> bool {
    value.is_finite() && value > 0.0 && value < 1.0
}

/// Whether `value` is a finite share in `(0, 1]`.
#[must_use]
pub(crate) fn valid_overlay_share(value: f32) -> bool {
    value.is_finite() && value > 0.0 && value <= 1.0
}

/// Smallest fraction of `available_px` that keeps `min_px` pixels.
#[must_use]
pub(crate) fn min_fraction(min_px: f32, available_px: f32) -> f32 {
    if min_px > 0.0 && available_px > 0.0 && min_px.is_finite() && available_px.is_finite() {
        min_px / available_px
    } else {
        0.0
    }
}

fn ceil_thousandth(value: f32) -> f32 {
    (value * 1000.0).ceil() / 1000.0
}

fn floor_thousandth(value: f32) -> f32 {
    (value * 1000.0).floor() / 1000.0
}

/// Clamps `requested` into `[lower, upper]` using thousandth-rounded bounds
/// so a displayed share never rounds below the pixel minimum.
///
/// Returns `requested` when the bounds are inverted or not finite.
#[must_use]
pub(crate) fn clamp_share(requested: f32, lower: f32, upper: f32) -> f32 {
    if !requested.is_finite() || !lower.is_finite() || !upper.is_finite() || lower > upper {
        return requested;
    }
    let floor = ceil_thousandth(lower);
    let ceiling = floor_thousandth(upper);
    if floor <= ceiling {
        requested.clamp(floor, ceiling)
    } else {
        requested.clamp(lower, upper)
    }
}

/// Reports the applied share, adding the requested value and the minimum when
/// clamping changed it.
#[must_use]
pub(crate) fn adjusted_message(label: &str, applied: f32, requested: f32, minimum: &str) -> String {
    if (applied - requested).abs() <= f32::EPSILON {
        format!("{label} {applied}")
    } else {
        format!("{label} {applied} (requested {requested}; {minimum})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_clamping_rounds_bounds_outward() {
        let lower = 96.0 / 999.0;
        let upper = 1.0 - lower;
        let clamped = clamp_share(0.01, lower, upper);
        assert!(clamped >= lower && clamped <= upper);
        assert_eq!(clamp_share(0.5, lower, upper), 0.5);
        assert_eq!(
            adjusted_message("ratio", clamped, 0.01, "minimum view width 96 px"),
            format!("ratio {clamped} (requested 0.01; minimum view width 96 px)")
        );
    }

    #[test]
    fn inverted_bounds_leave_the_request_untouched() {
        assert_eq!(clamp_share(0.3, 0.6, 0.4), 0.3);
        assert_eq!(min_fraction(24.0, 0.0), 0.0);
    }

    #[test]
    fn share_predicates_share_the_open_and_half_open_ranges() {
        assert!(valid_share(0.5));
        assert!(!valid_share(0.0));
        assert!(!valid_share(1.0));
        assert!(!valid_share(f32::NAN));
        assert!(valid_overlay_share(1.0));
        assert!(!valid_overlay_share(0.0));
        assert!(!valid_overlay_share(1.001));
    }
}
