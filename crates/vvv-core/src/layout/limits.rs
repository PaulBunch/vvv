// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Pixel-based minimum size bounds for view layout shares.

use crate::clamp;
use crate::focus::ViewId;

use super::{
    LayoutNode, LayoutRect, LayoutTree, MIN_VIEW_HEIGHT_CSS, MIN_VIEW_WIDTH_CSS, Orientation,
    first_leaf, last_leaf, node_contains, split_rects,
};

struct SplitMetrics {
    orientation: Orientation,
    origin: f32,
    available: f32,
    lower: f32,
    upper: f32,
}

fn min_extent(node: &LayoutNode, orientation: Orientation, separator: f32) -> f32 {
    match node {
        LayoutNode::Leaf { .. } => match orientation {
            Orientation::Horizontal => MIN_VIEW_WIDTH_CSS,
            Orientation::Vertical => MIN_VIEW_HEIGHT_CSS,
        },
        LayoutNode::Split {
            orientation: split_orientation,
            first,
            second,
            ..
        } => {
            let first_min = min_extent(first, orientation, separator);
            let second_min = min_extent(second, orientation, separator);
            if *split_orientation == orientation {
                first_min + second_min + separator.max(0.0)
            } else {
                first_min.max(second_min)
            }
        }
    }
}

fn split_metrics(
    orientation: Orientation,
    area: LayoutRect,
    first: &LayoutNode,
    second: &LayoutNode,
    separator: f32,
) -> Option<SplitMetrics> {
    let separator = separator.max(0.0);
    let (origin, extent) = match orientation {
        Orientation::Horizontal => (area.x, area.width),
        Orientation::Vertical => (area.y, area.height),
    };
    let available = extent - separator;
    if !available.is_finite() || available <= 0.0 {
        return None;
    }
    let first_min = min_extent(first, orientation, separator);
    let second_min = min_extent(second, orientation, separator);
    if first_min + second_min > available {
        return None;
    }
    let lower = clamp::min_fraction(first_min, available);
    let upper = 1.0 - clamp::min_fraction(second_min, available);
    (lower <= upper).then_some(SplitMetrics {
        orientation,
        origin,
        available,
        lower,
        upper,
    })
}

fn view_split_metrics(
    node: &LayoutNode,
    area: LayoutRect,
    view: ViewId,
    separator: f32,
) -> Option<(SplitMetrics, bool)> {
    match node {
        LayoutNode::Leaf { .. } => None,
        LayoutNode::Split {
            orientation,
            ratio,
            first,
            second,
            ..
        } => {
            if matches!(first.as_ref(), LayoutNode::Leaf { view: leaf } if *leaf == view) {
                let metrics = split_metrics(*orientation, area, first, second, separator)?;
                return Some((metrics, true));
            }
            if matches!(second.as_ref(), LayoutNode::Leaf { view: leaf } if *leaf == view) {
                let metrics = split_metrics(*orientation, area, first, second, separator)?;
                return Some((metrics, false));
            }
            let (first_area, _, second_area) = split_rects(area, *orientation, *ratio, separator);
            if node_contains(first, view) {
                view_split_metrics(first, first_area, view, separator)
            } else if node_contains(second, view) {
                view_split_metrics(second, second_area, view, separator)
            } else {
                None
            }
        }
    }
}

fn separator_split_metrics(
    node: &LayoutNode,
    area: LayoutRect,
    first_view: ViewId,
    second_view: ViewId,
    separator: f32,
) -> Option<SplitMetrics> {
    match node {
        LayoutNode::Leaf { .. } => None,
        LayoutNode::Split {
            orientation,
            first,
            second,
            ..
        } => {
            if node_contains(first, first_view)
                && node_contains(second, second_view)
                && last_leaf(first) == Some(first_view)
                && first_leaf(second) == Some(second_view)
            {
                return split_metrics(*orientation, area, first, second, separator);
            }
            let first_holds_both =
                node_contains(first, first_view) && node_contains(first, second_view);
            if first_holds_both {
                return separator_split_metrics(first, area, first_view, second_view, separator);
            }
            let second_holds_both =
                node_contains(second, first_view) && node_contains(second, second_view);
            if second_holds_both {
                return separator_split_metrics(second, area, first_view, second_view, separator);
            }
            None
        }
    }
}

impl LayoutTree {
    /// Allowed share range for `view` in its parent split at `area`, with the
    /// split orientation. `None` when the view has no parent split or the area
    /// cannot keep the minimum view width/height.
    #[must_use]
    pub fn view_ratio_bounds(
        &self,
        view: ViewId,
        area: LayoutRect,
        separator: f32,
    ) -> Option<(f32, f32, Orientation)> {
        let root = self.root.as_ref()?;
        let (metrics, is_first) = view_split_metrics(root, area, view, separator)?;
        if is_first {
            Some((metrics.lower, metrics.upper, metrics.orientation))
        } else {
            Some((
                1.0 - metrics.upper,
                1.0 - metrics.lower,
                metrics.orientation,
            ))
        }
    }

    /// Clamps a view share so both sides keep the minimum view width/height
    /// for the reported layout area.
    #[must_use]
    pub fn clamp_view_ratio(
        &self,
        view: ViewId,
        share: f32,
        area: LayoutRect,
        separator: f32,
    ) -> Option<(f32, Orientation)> {
        let (lower, upper, orientation) = self.view_ratio_bounds(view, area, separator)?;
        Some((clamp::clamp_share(share, lower, upper), orientation))
    }

    /// Ratio for dragging the separator between two edge views to `position`
    /// (CSS px along the split axis). `area` is the parent split area.
    #[must_use]
    pub fn separator_ratio_at(
        &self,
        first_view: ViewId,
        second_view: ViewId,
        area: LayoutRect,
        position: f32,
        separator: f32,
    ) -> Option<f32> {
        let root = self.root.as_ref()?;
        let metrics = separator_split_metrics(root, area, first_view, second_view, separator)?;
        let raw = (position - metrics.origin) / metrics.available;
        if !raw.is_finite() {
            return None;
        }
        let ratio = raw.clamp(metrics.lower, metrics.upper);
        (ratio > 0.0 && ratio < 1.0).then_some(ratio)
    }
}
