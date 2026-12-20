// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! View layout tree: leaves are views, split nodes carry orientation and a
//! share ratio. Used for placement, geometry, snapshot persistence and ratio
//! edits from commands and the GUI separator drag.

use serde::{Deserialize, Serialize};

use crate::focus::ViewId;
use crate::state::SplitSide;

/// Minimum width of a view cell kept by ratio edits and separator drags.
pub const MIN_VIEW_WIDTH_CSS: f32 = 96.0;
/// Minimum height of a view cell kept by ratio edits and separator drags.
pub const MIN_VIEW_HEIGHT_CSS: f32 = 24.0;
/// Thickness of the separator reserved between adjacent views, in CSS px.
pub const VIEW_SEPARATOR_CSS: f32 = 1.0;
/// Hit area on each side of a view separator, in CSS px.
pub const VIEW_SEPARATOR_HIT_CSS: f32 = 4.0;

/// Split direction of a layout node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    /// Left and right children.
    #[default]
    Horizontal,
    /// Top and bottom children.
    Vertical,
}

impl Orientation {
    /// Orientation used by a placement side.
    #[must_use]
    pub const fn for_side(side: SplitSide) -> Self {
        match side {
            SplitSide::Left | SplitSide::Right => Self::Horizontal,
            SplitSide::Top | SplitSide::Bottom => Self::Vertical,
        }
    }
}

/// One node of the view layout tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum LayoutNode {
    /// A view leaf.
    Leaf {
        /// Layout leaf view id.
        view: ViewId,
    },
    /// A split with a first (`left`/`top`) and a second (`right`/`bottom`) child.
    Split {
        /// Stable branch id of this split node.
        #[serde(default)]
        branch: BranchId,
        /// Split orientation.
        orientation: Orientation,
        /// Share of the first child in the split area, in `(0, 1)`.
        ratio: f32,
        /// First child (left or top).
        first: Box<LayoutNode>,
        /// Second child (right or bottom).
        second: Box<LayoutNode>,
    },
}

/// A rectangle in CSS px coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LayoutRect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl LayoutRect {
    /// Right edge.
    #[must_use]
    pub fn right(self) -> f32 {
        self.x + self.width
    }

    /// Bottom edge.
    #[must_use]
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }
}

/// One view leaf rectangle in the computed layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutLeaf {
    /// View shown in this cell.
    pub view: ViewId,
    /// Cell rectangle.
    pub rect: LayoutRect,
}

/// One separator boundary between two layout subtrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutSeparator {
    /// Split orientation.
    pub orientation: Orientation,
    /// The 1px separator strip.
    pub rect: LayoutRect,
    /// The full area of the parent split, including the separator.
    pub area: LayoutRect,
    /// Rightmost (or bottom-most) leaf of the first subtree.
    pub first_view: ViewId,
    /// Leftmost (or top-most) leaf of the second subtree.
    pub second_view: ViewId,
    /// Current ratio of the first subtree.
    pub ratio: f32,
}

/// Errors from layout tree operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    /// The view is not a leaf of the tree.
    UnknownView(ViewId),
    /// The branch id is not present in the tree.
    UnknownBranch(BranchId),
    /// The view is already present in the tree.
    DuplicateView(ViewId),
    /// Attempt to place a view relative to itself.
    SameView,
    /// No other view is available as a relative placement anchor.
    NoAnchor,
    /// The layout root is a leaf or empty and has no split branch.
    NoRootBranch,
    /// The view has no parent split (it is the root leaf).
    NoParent(ViewId),
    /// Ratio is not a finite value strictly between 0 and 1.
    InvalidRatio,
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownView(view) => write!(f, "unknown view `{view}`"),
            Self::UnknownBranch(branch) => write!(f, "unknown branch `b{branch}`"),
            Self::DuplicateView(view) => write!(f, "view `{view}` is already in the layout"),
            Self::SameView => write!(f, "a view cannot be placed relative to itself"),
            Self::NoAnchor => write!(f, "no other view is available for relative placement"),
            Self::NoRootBranch => write!(f, "the layout root has no split branch"),
            Self::NoParent(view) => write!(f, "view `{view}` has no parent split"),
            Self::InvalidRatio => write!(f, "ratio must be finite and strictly between 0 and 1"),
        }
    }
}

impl std::error::Error for LayoutError {}

/// Rooted layout tree of views.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutTree {
    root: Option<LayoutNode>,
    #[serde(default)]
    next_branch_id: u32,
}

impl Default for LayoutTree {
    fn default() -> Self {
        Self {
            root: None,
            next_branch_id: 1,
        }
    }
}

impl LayoutTree {
    /// An empty layout tree.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Root node, if any views exist.
    #[must_use]
    pub fn root(&self) -> Option<&LayoutNode> {
        self.root.as_ref()
    }

    /// Whether the tree has no views.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    /// Leaves in visual order.
    #[must_use]
    pub fn leaves(&self) -> Vec<ViewId> {
        let mut leaves = Vec::new();
        if let Some(root) = &self.root {
            collect_leaves(root, &mut leaves);
        }
        leaves
    }

    /// Whether `view` is a leaf.
    #[must_use]
    pub fn contains(&self, view: ViewId) -> bool {
        self.root
            .as_ref()
            .is_some_and(|root| node_contains(root, view))
    }

    /// Builds an equal-share linear layout in the given orientation.
    #[must_use]
    pub fn from_linear(views: &[ViewId], orientation: Orientation) -> Self {
        let mut next_branch_id = 1;
        let root = linear_node(views, orientation, &mut next_branch_id);
        Self {
            root,
            next_branch_id,
        }
    }

    /// Validates that each leaf is unique, branch ids are unique and nonzero,
    /// and every split ratio is in `(0, 1)`.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let Some(root) = &self.root else {
            return true;
        };
        let mut seen_views = Vec::new();
        let mut seen_branches = Vec::new();
        validate_node(root, &mut seen_views, &mut seen_branches)
    }

    /// Whether the tree is valid and its leaves are exactly `views`.
    #[must_use]
    pub fn matches_views(&self, views: &[ViewId]) -> bool {
        self.is_valid() && self.leaves() == views
    }

    /// Inserts `new_view` as the root leaf, or splits `anchor`'s cell on `side`.
    ///
    /// # Errors
    ///
    /// [`LayoutError::DuplicateView`] when `new_view` already exists,
    /// [`LayoutError::UnknownView`] when the tree is non-empty and `anchor`
    /// is missing or not a leaf.
    pub fn place_new(
        &mut self,
        new_view: ViewId,
        anchor: Option<ViewId>,
        side: SplitSide,
    ) -> Result<(), LayoutError> {
        if self.contains(new_view) {
            return Err(LayoutError::DuplicateView(new_view));
        }
        if self.root.is_none() {
            self.root = Some(LayoutNode::Leaf { view: new_view });
            return Ok(());
        }
        let anchor = anchor.ok_or(LayoutError::NoAnchor)?;
        if !self.contains(anchor) {
            return Err(LayoutError::UnknownView(anchor));
        }
        let branch = self.alloc_branch();
        let root = self.root.as_mut().ok_or(LayoutError::NoAnchor)?;
        split_leaf(root, anchor, new_view, side, branch)
    }

    /// Removes a leaf and collapses its parent when only one child remains.
    ///
    /// # Errors
    ///
    /// [`LayoutError::UnknownView`] when `view` is not present.
    pub fn remove(&mut self, view: ViewId) -> Result<(), LayoutError> {
        let Some(root) = self.root.take() else {
            return Err(LayoutError::UnknownView(view));
        };
        let (node, removed) = remove_node(root, view);
        self.root = node;
        if !removed {
            return Err(LayoutError::UnknownView(view));
        }
        Ok(())
    }

    /// Moves `view` next to leaf `anchor` on `side`.
    ///
    /// # Errors
    ///
    /// See [`LayoutError`] for unknown views, same view or duplicate placement.
    pub fn move_relative(
        &mut self,
        view: ViewId,
        anchor: ViewId,
        side: SplitSide,
    ) -> Result<(), LayoutError> {
        self.move_relative_anchor(view, LayoutAnchor::View(anchor), side)
    }

    /// Moves `view` to `to_index` in leaf order.
    ///
    /// # Errors
    ///
    /// [`LayoutError::UnknownView`] when `view` is not present.
    pub fn move_to_index(&mut self, view: ViewId, to_index: usize) -> Result<(), LayoutError> {
        let leaves = self.leaves();
        if !leaves.contains(&view) {
            return Err(LayoutError::UnknownView(view));
        }
        let remaining: Vec<ViewId> = leaves.into_iter().filter(|id| *id != view).collect();
        let Some(first) = remaining.first().copied() else {
            return Ok(());
        };
        if to_index == 0 {
            return self.move_relative(view, first, SplitSide::Left);
        }
        let last = remaining.last().copied().unwrap_or(first);
        if to_index >= remaining.len() {
            return self.move_relative(view, last, SplitSide::Right);
        }
        let anchor = remaining.get(to_index).copied().unwrap_or(last);
        self.move_relative(view, anchor, SplitSide::Left)
    }

    /// Sets the share of `view` inside its parent split.
    ///
    /// # Errors
    ///
    /// [`LayoutError::UnknownView`], [`LayoutError::NoParent`] for the root
    /// leaf, or [`LayoutError::InvalidRatio`] for a ratio outside `(0, 1)`.
    pub fn set_ratio_for_view(&mut self, view: ViewId, share: f32) -> Result<(), LayoutError> {
        if !valid_ratio(share) {
            return Err(LayoutError::InvalidRatio);
        }
        let root = self.root.as_mut().ok_or(LayoutError::UnknownView(view))?;
        set_ratio_node(root, view, share)
    }

    /// Sets the split ratio between two adjacent leaves across a separator.
    ///
    /// `first_view` is the edge leaf of the first subtree and `second_view`
    /// the edge leaf of the second subtree, as reported by
    /// [`Self::separators`].
    ///
    /// # Errors
    ///
    /// [`LayoutError::UnknownView`] when no such split exists, or
    /// [`LayoutError::InvalidRatio`] for a ratio outside `(0, 1)`.
    pub fn set_separator_ratio(
        &mut self,
        first_view: ViewId,
        second_view: ViewId,
        share: f32,
    ) -> Result<(), LayoutError> {
        if !valid_ratio(share) {
            return Err(LayoutError::InvalidRatio);
        }
        let root = self
            .root
            .as_mut()
            .ok_or(LayoutError::UnknownView(first_view))?;
        if set_separator_node(root, first_view, second_view, share) {
            Ok(())
        } else {
            Err(LayoutError::UnknownView(first_view))
        }
    }

    /// Share of `view` inside its parent split, if it has one.
    #[must_use]
    pub fn ratio_for_view(&self, view: ViewId) -> Option<f32> {
        let root = self.root.as_ref()?;
        ratio_node(root, view)
    }

    /// Computes leaf rectangles tiling `area` with `separator` px gaps.
    #[must_use]
    pub fn leaf_rects(&self, area: LayoutRect, separator: f32) -> Vec<LayoutLeaf> {
        let mut leaves = Vec::new();
        if let Some(root) = &self.root {
            collect_rects(root, area, separator, &mut leaves);
        }
        leaves
    }

    /// Computes separator strips and their parent split areas.
    #[must_use]
    pub fn separators(&self, area: LayoutRect, separator: f32) -> Vec<LayoutSeparator> {
        let mut separators = Vec::new();
        if let Some(root) = &self.root {
            collect_separators(root, area, separator, &mut separators);
        }
        separators
    }
}

fn valid_ratio(ratio: f32) -> bool {
    ratio.is_finite() && ratio > 0.0 && ratio < 1.0
}

fn collect_leaves(node: &LayoutNode, out: &mut Vec<ViewId>) {
    match node {
        LayoutNode::Leaf { view } => out.push(*view),
        LayoutNode::Split { first, second, .. } => {
            collect_leaves(first, out);
            collect_leaves(second, out);
        }
    }
}

fn node_contains(node: &LayoutNode, view: ViewId) -> bool {
    match node {
        LayoutNode::Leaf { view: leaf } => *leaf == view,
        LayoutNode::Split { first, second, .. } => {
            node_contains(first, view) || node_contains(second, view)
        }
    }
}

fn first_leaf(node: &LayoutNode) -> Option<ViewId> {
    match node {
        LayoutNode::Leaf { view } => Some(*view),
        LayoutNode::Split { first, .. } => first_leaf(first),
    }
}

fn last_leaf(node: &LayoutNode) -> Option<ViewId> {
    match node {
        LayoutNode::Leaf { view } => Some(*view),
        LayoutNode::Split { second, .. } => last_leaf(second),
    }
}

fn linear_node(
    views: &[ViewId],
    orientation: Orientation,
    next_branch: &mut u32,
) -> Option<LayoutNode> {
    match views {
        [] => None,
        [view] => Some(LayoutNode::Leaf { view: *view }),
        _ => {
            let branch = BranchId::from_raw(*next_branch);
            *next_branch = (*next_branch).saturating_add(1).max(1);
            let mid = views.len() / 2;
            let (first_views, second_views) = views.split_at(mid);
            let ratio = mid as f32 / views.len() as f32;
            let first = linear_node(first_views, orientation, next_branch)?;
            let second = linear_node(second_views, orientation, next_branch)?;
            Some(LayoutNode::Split {
                branch,
                orientation,
                ratio,
                first: Box::new(first),
                second: Box::new(second),
            })
        }
    }
}

fn validate_node(node: &LayoutNode, seen: &mut Vec<ViewId>, branches: &mut Vec<BranchId>) -> bool {
    match node {
        LayoutNode::Leaf { view } => {
            if seen.contains(view) {
                return false;
            }
            seen.push(*view);
            true
        }
        LayoutNode::Split {
            branch,
            ratio,
            first,
            second,
            ..
        } => {
            if branch.get() == 0 || branches.contains(branch) {
                return false;
            }
            branches.push(*branch);
            valid_ratio(*ratio)
                && validate_node(first, seen, branches)
                && validate_node(second, seen, branches)
        }
    }
}

pub(super) fn split_leaf(
    node: &mut LayoutNode,
    anchor: ViewId,
    new_view: ViewId,
    side: SplitSide,
    branch: BranchId,
) -> Result<(), LayoutError> {
    match node {
        LayoutNode::Leaf { view } if *view == anchor => {
            let old = LayoutNode::Leaf { view: anchor };
            let new = LayoutNode::Leaf { view: new_view };
            let (first, second) = match side {
                SplitSide::Left | SplitSide::Top => (new, old),
                SplitSide::Right | SplitSide::Bottom => (old, new),
            };
            *node = LayoutNode::Split {
                branch,
                orientation: Orientation::for_side(side),
                ratio: 0.5,
                first: Box::new(first),
                second: Box::new(second),
            };
            Ok(())
        }
        LayoutNode::Leaf { .. } => Err(LayoutError::UnknownView(anchor)),
        LayoutNode::Split { first, second, .. } => {
            if node_contains(first, anchor) {
                split_leaf(first, anchor, new_view, side, branch)
            } else if node_contains(second, anchor) {
                split_leaf(second, anchor, new_view, side, branch)
            } else {
                Err(LayoutError::UnknownView(anchor))
            }
        }
    }
}

fn remove_node(node: LayoutNode, view: ViewId) -> (Option<LayoutNode>, bool) {
    match node {
        LayoutNode::Leaf { view: leaf } if leaf == view => (None, true),
        LayoutNode::Leaf { .. } => (Some(node), false),
        LayoutNode::Split {
            branch,
            orientation,
            ratio,
            first,
            second,
        } => {
            if node_contains(&first, view) {
                return match remove_node(*first, view) {
                    (Some(first), removed) => (
                        Some(LayoutNode::Split {
                            branch,
                            orientation,
                            ratio,
                            first: Box::new(first),
                            second,
                        }),
                        removed,
                    ),
                    (None, _) => (Some(*second), true),
                };
            }
            if node_contains(&second, view) {
                return match remove_node(*second, view) {
                    (Some(second), removed) => (
                        Some(LayoutNode::Split {
                            branch,
                            orientation,
                            ratio,
                            first,
                            second: Box::new(second),
                        }),
                        removed,
                    ),
                    (None, _) => (Some(*first), true),
                };
            }
            (
                Some(LayoutNode::Split {
                    branch,
                    orientation,
                    ratio,
                    first,
                    second,
                }),
                false,
            )
        }
    }
}

fn set_ratio_node(node: &mut LayoutNode, view: ViewId, share: f32) -> Result<(), LayoutError> {
    match node {
        LayoutNode::Leaf { .. } => Err(LayoutError::NoParent(view)),
        LayoutNode::Split {
            ratio,
            first,
            second,
            ..
        } => {
            if matches!(first.as_ref(), LayoutNode::Leaf { view: leaf } if *leaf == view) {
                *ratio = share;
                return Ok(());
            }
            if matches!(second.as_ref(), LayoutNode::Leaf { view: leaf } if *leaf == view) {
                *ratio = 1.0 - share;
                return Ok(());
            }
            if node_contains(first, view) {
                return set_ratio_node(first.as_mut(), view, share);
            }
            if node_contains(second, view) {
                return set_ratio_node(second.as_mut(), view, share);
            }
            Err(LayoutError::UnknownView(view))
        }
    }
}

fn ratio_node(node: &LayoutNode, view: ViewId) -> Option<f32> {
    match node {
        LayoutNode::Leaf { .. } => None,
        LayoutNode::Split {
            ratio,
            first,
            second,
            ..
        } => {
            if matches!(first.as_ref(), LayoutNode::Leaf { view: leaf } if *leaf == view) {
                return Some(*ratio);
            }
            if matches!(second.as_ref(), LayoutNode::Leaf { view: leaf } if *leaf == view) {
                return Some(1.0 - *ratio);
            }
            if node_contains(first, view) {
                ratio_node(first, view)
            } else if node_contains(second, view) {
                ratio_node(second, view)
            } else {
                None
            }
        }
    }
}

fn set_separator_node(
    node: &mut LayoutNode,
    first_edge: ViewId,
    second_edge: ViewId,
    share: f32,
) -> bool {
    match node {
        LayoutNode::Leaf { .. } => false,
        LayoutNode::Split {
            ratio,
            first,
            second,
            ..
        } => {
            if node_contains(first, first_edge)
                && node_contains(second, second_edge)
                && last_leaf(first) == Some(first_edge)
                && first_leaf(second) == Some(second_edge)
            {
                *ratio = share;
                return true;
            }
            let first_holds_both =
                node_contains(first, first_edge) && node_contains(first, second_edge);
            if first_holds_both {
                return set_separator_node(first.as_mut(), first_edge, second_edge, share);
            }
            let second_holds_both =
                node_contains(second, first_edge) && node_contains(second, second_edge);
            if second_holds_both {
                return set_separator_node(second.as_mut(), first_edge, second_edge, share);
            }
            false
        }
    }
}

fn split_rects(
    area: LayoutRect,
    orientation: Orientation,
    ratio: f32,
    separator: f32,
) -> (LayoutRect, LayoutRect, LayoutRect) {
    let ratio = if ratio.is_finite() {
        ratio.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let separator = separator.max(0.0);
    match orientation {
        Orientation::Horizontal => {
            let available = (area.width - separator).max(0.0);
            let first_width = available * ratio;
            let second_width = (available - first_width).max(0.0);
            let first = LayoutRect {
                x: area.x,
                y: area.y,
                width: first_width,
                height: area.height,
            };
            let sep = LayoutRect {
                x: area.x + first_width,
                y: area.y,
                width: separator,
                height: area.height,
            };
            let second = LayoutRect {
                x: area.x + first_width + separator,
                y: area.y,
                width: second_width,
                height: area.height,
            };
            (first, sep, second)
        }
        Orientation::Vertical => {
            let available = (area.height - separator).max(0.0);
            let first_height = available * ratio;
            let second_height = (available - first_height).max(0.0);
            let first = LayoutRect {
                x: area.x,
                y: area.y,
                width: area.width,
                height: first_height,
            };
            let sep = LayoutRect {
                x: area.x,
                y: area.y + first_height,
                width: area.width,
                height: separator,
            };
            let second = LayoutRect {
                x: area.x,
                y: area.y + first_height + separator,
                width: area.width,
                height: second_height,
            };
            (first, sep, second)
        }
    }
}

fn collect_rects(node: &LayoutNode, area: LayoutRect, separator: f32, out: &mut Vec<LayoutLeaf>) {
    match node {
        LayoutNode::Leaf { view } => out.push(LayoutLeaf {
            view: *view,
            rect: area,
        }),
        LayoutNode::Split {
            orientation,
            ratio,
            first,
            second,
            ..
        } => {
            let (first_area, _, second_area) = split_rects(area, *orientation, *ratio, separator);
            collect_rects(first, first_area, separator, out);
            collect_rects(second, second_area, separator, out);
        }
    }
}

fn collect_separators(
    node: &LayoutNode,
    area: LayoutRect,
    separator: f32,
    out: &mut Vec<LayoutSeparator>,
) {
    match node {
        LayoutNode::Leaf { .. } => {}
        LayoutNode::Split {
            orientation,
            ratio,
            first,
            second,
            ..
        } => {
            let (first_area, sep_rect, second_area) =
                split_rects(area, *orientation, *ratio, separator);
            if let (Some(first_view), Some(second_view)) = (last_leaf(first), first_leaf(second)) {
                out.push(LayoutSeparator {
                    orientation: *orientation,
                    rect: sep_rect,
                    area,
                    first_view,
                    second_view,
                    ratio: *ratio,
                });
            }
            collect_separators(first, first_area, separator, out);
            collect_separators(second, second_area, separator, out);
        }
    }
}

mod branch;
mod limits;
#[cfg(test)]
mod tests;
mod view_kind;

pub use branch::{BranchId, LayoutAnchor};
pub use view_kind::ViewKind;
