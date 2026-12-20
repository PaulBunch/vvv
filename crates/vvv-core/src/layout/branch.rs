// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Stable branch ids and anchor placement for the view layout tree.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::{LayoutError, LayoutNode, LayoutTree, node_contains, split_leaf};
use crate::focus::ViewId;
use crate::state::SplitSide;

/// Stable session-scoped layout branch id (`1`, `2`, ...).
///
/// Assigned when a split node is created, preserved when a branch is wrapped
/// or promoted, and never reused after collapse within a session.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct BranchId(u32);

impl BranchId {
    /// Builds a valid branch id; zero is not a valid id.
    #[must_use]
    pub const fn new(raw: u32) -> Option<Self> {
        if raw == 0 { None } else { Some(Self(raw)) }
    }

    /// Returns the numeric id.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    pub(super) const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    /// Parses a bare positive decimal id.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        raw.parse::<u32>().ok().and_then(Self::new)
    }
}

impl fmt::Display for BranchId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Placement anchor for a layout move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LayoutAnchor {
    /// Another view leaf.
    View(ViewId),
    /// An existing split branch id.
    Branch(BranchId),
    /// The current root split branch.
    Root,
}

impl LayoutAnchor {
    /// Parses the canonical `relative-to=` syntax: bare view id, `b<id>` or `root`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.eq_ignore_ascii_case("root") {
            return Some(Self::Root);
        }
        if let Some(digits) = raw.strip_prefix('b').or_else(|| raw.strip_prefix('B')) {
            return BranchId::parse(digits).map(Self::Branch);
        }
        ViewId::parse(raw).ok().map(Self::View)
    }
}

impl LayoutTree {
    /// Branch id of the root split, if the root is a split.
    #[must_use]
    pub fn root_branch(&self) -> Option<BranchId> {
        match self.root.as_ref()? {
            LayoutNode::Split { branch, .. } => Some(*branch),
            LayoutNode::Leaf { .. } => None,
        }
    }

    /// Whether a split node with `branch` exists.
    #[must_use]
    pub fn contains_branch(&self, branch: BranchId) -> bool {
        self.root
            .as_ref()
            .is_some_and(|root| node_contains_branch(root, branch))
    }

    /// Immediate parent split branch id of `view`, if any.
    #[must_use]
    pub fn parent_branch(&self, view: ViewId) -> Option<BranchId> {
        parent_branch_node(self.root.as_ref()?, view)
    }

    /// Moves `view` next to an anchor view, branch or the current root branch.
    ///
    /// All validation happens before any tree or counter mutation.
    ///
    /// # Errors
    ///
    /// See [`LayoutError`] for unknown views or branches, a leaf root anchor,
    /// the same view anchor or a non-splittable tree.
    pub fn move_relative_anchor(
        &mut self,
        view: ViewId,
        anchor: LayoutAnchor,
        side: SplitSide,
    ) -> Result<(), LayoutError> {
        match anchor {
            LayoutAnchor::View(anchor_view) => {
                if view == anchor_view {
                    return Err(LayoutError::SameView);
                }
                if !self.contains(view) {
                    return Err(LayoutError::UnknownView(view));
                }
                if !self.contains(anchor_view) {
                    return Err(LayoutError::UnknownView(anchor_view));
                }
                self.remove(view)?;
                let branch = self.alloc_branch();
                let root = self.root.as_mut().ok_or(LayoutError::NoAnchor)?;
                split_leaf(root, anchor_view, view, side, branch)
            }
            LayoutAnchor::Branch(target) => {
                if !self.contains_branch(target) {
                    return Err(LayoutError::UnknownBranch(target));
                }
                if !self.contains(view) {
                    return Err(LayoutError::UnknownView(view));
                }
                let promoted = self.promoted_sibling_anchor(target, view);
                self.remove(view)?;
                let anchor = promoted.unwrap_or(LayoutAnchor::Branch(target));
                self.place_after_removal(view, anchor, side)
            }
            LayoutAnchor::Root => {
                let target = self.root_branch().ok_or(LayoutError::NoRootBranch)?;
                if !self.contains(view) {
                    return Err(LayoutError::UnknownView(view));
                }
                let promoted = self.promoted_sibling_anchor(target, view);
                self.remove(view)?;
                let anchor = promoted.unwrap_or(LayoutAnchor::Branch(target));
                self.place_after_removal(view, anchor, side)
            }
        }
    }

    pub(super) fn alloc_branch(&mut self) -> BranchId {
        let mut next = self.next_branch_id.max(1);
        while self.contains_branch(BranchId(next)) {
            next = next.saturating_add(1);
        }
        self.next_branch_id = next.saturating_add(1);
        BranchId(next)
    }

    /// Renumbers missing or duplicate branch ids in pre-order and aligns the
    /// next-id counter above every existing branch.
    pub(crate) fn normalize_branches(&mut self) {
        let mut ids = Vec::new();
        if let Some(root) = &self.root {
            collect_branch_ids(root, &mut ids);
        }
        let unique = {
            let mut sorted = ids.clone();
            sorted.sort_unstable();
            sorted.dedup();
            sorted.len() == ids.len()
        };
        if unique && ids.iter().all(|id| id.get() != 0) {
            let max = ids.iter().map(|id| id.get()).max().unwrap_or(0);
            self.next_branch_id = self.next_branch_id.max(max.saturating_add(1)).max(1);
            return;
        }
        let mut next = 1u32;
        if let Some(root) = &mut self.root {
            renumber_branches(root, &mut next);
        }
        self.next_branch_id = next;
    }

    fn place_after_removal(
        &mut self,
        view: ViewId,
        anchor: LayoutAnchor,
        side: SplitSide,
    ) -> Result<(), LayoutError> {
        let anchor = match anchor {
            LayoutAnchor::Root => {
                LayoutAnchor::Branch(self.root_branch().ok_or(LayoutError::NoRootBranch)?)
            }
            other => other,
        };
        if self.root.is_none() {
            return Err(LayoutError::NoAnchor);
        }
        let branch = self.alloc_branch();
        let root = self.root.as_mut().ok_or(LayoutError::NoAnchor)?;
        match anchor {
            LayoutAnchor::View(anchor_view) => split_leaf(root, anchor_view, view, side, branch),
            LayoutAnchor::Branch(target) => split_branch(root, target, view, side, branch),
            LayoutAnchor::Root => Err(LayoutError::NoRootBranch),
        }
    }

    fn promoted_sibling_anchor(&self, target: BranchId, view: ViewId) -> Option<LayoutAnchor> {
        let node = find_branch_node(self.root.as_ref()?, target)?;
        let LayoutNode::Split { first, second, .. } = node else {
            return None;
        };
        let sibling = match (first.as_ref(), second.as_ref()) {
            (LayoutNode::Leaf { view: leaf }, _) if *leaf == view => second.as_ref(),
            (_, LayoutNode::Leaf { view: leaf }) if *leaf == view => first.as_ref(),
            _ => return None,
        };
        Some(node_anchor(sibling))
    }
}

fn node_anchor(node: &LayoutNode) -> LayoutAnchor {
    match node {
        LayoutNode::Leaf { view } => LayoutAnchor::View(*view),
        LayoutNode::Split { branch, .. } => LayoutAnchor::Branch(*branch),
    }
}

fn find_branch_node(node: &LayoutNode, target: BranchId) -> Option<&LayoutNode> {
    match node {
        LayoutNode::Leaf { .. } => None,
        LayoutNode::Split {
            branch,
            first,
            second,
            ..
        } => {
            if *branch == target {
                return Some(node);
            }
            find_branch_node(first, target).or_else(|| find_branch_node(second, target))
        }
    }
}

fn node_contains_branch(node: &LayoutNode, target: BranchId) -> bool {
    match node {
        LayoutNode::Leaf { .. } => false,
        LayoutNode::Split {
            branch,
            first,
            second,
            ..
        } => {
            *branch == target
                || node_contains_branch(first, target)
                || node_contains_branch(second, target)
        }
    }
}

fn parent_branch_node(node: &LayoutNode, view: ViewId) -> Option<BranchId> {
    match node {
        LayoutNode::Leaf { .. } => None,
        LayoutNode::Split {
            branch,
            first,
            second,
            ..
        } => {
            if matches!(first.as_ref(), LayoutNode::Leaf { view: leaf } if *leaf == view)
                || matches!(second.as_ref(), LayoutNode::Leaf { view: leaf } if *leaf == view)
            {
                return Some(*branch);
            }
            if node_contains(first, view) {
                parent_branch_node(first, view)
            } else if node_contains(second, view) {
                parent_branch_node(second, view)
            } else {
                None
            }
        }
    }
}

fn split_branch(
    node: &mut LayoutNode,
    target: BranchId,
    new_view: ViewId,
    side: SplitSide,
    branch: BranchId,
) -> Result<(), LayoutError> {
    let matches_self = matches!(node, LayoutNode::Split { branch, .. } if *branch == target);
    if matches_self {
        let old = std::mem::replace(node, LayoutNode::Leaf { view: new_view });
        let fresh = LayoutNode::Leaf { view: new_view };
        let (first, second) = match side {
            SplitSide::Left | SplitSide::Top => (fresh, old),
            SplitSide::Right | SplitSide::Bottom => (old, fresh),
        };
        *node = LayoutNode::Split {
            branch,
            orientation: super::Orientation::for_side(side),
            ratio: 0.5,
            first: Box::new(first),
            second: Box::new(second),
        };
        return Ok(());
    }
    match node {
        LayoutNode::Leaf { .. } => Err(LayoutError::UnknownBranch(target)),
        LayoutNode::Split { first, second, .. } => {
            if node_contains_branch(first, target) {
                split_branch(first, target, new_view, side, branch)
            } else if node_contains_branch(second, target) {
                split_branch(second, target, new_view, side, branch)
            } else {
                Err(LayoutError::UnknownBranch(target))
            }
        }
    }
}

fn collect_branch_ids(node: &LayoutNode, out: &mut Vec<BranchId>) {
    if let LayoutNode::Split {
        branch,
        first,
        second,
        ..
    } = node
    {
        out.push(*branch);
        collect_branch_ids(first, out);
        collect_branch_ids(second, out);
    }
}

fn renumber_branches(node: &mut LayoutNode, next: &mut u32) {
    if let LayoutNode::Split {
        branch,
        first,
        second,
        ..
    } = node
    {
        *branch = BranchId(*next);
        *next = (*next).saturating_add(1).max(1);
        renumber_branches(first, next);
        renumber_branches(second, next);
    }
}
