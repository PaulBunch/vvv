// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Layout-tree integration for [`FocusState`] and [`CoreState`].

use std::collections::BTreeMap;

use super::{FocusError, FocusSnapshot, FocusState, PRIMARY_PANE, ViewFocus, ViewId};
use crate::CoreState;
use crate::CursorSettings;
use crate::layout::{BranchId, LayoutAnchor, LayoutError, LayoutTree, ViewKind};
use crate::state::{SplitSide, ViewContent};

impl FocusState {
    /// View type of an existing view.
    #[must_use]
    pub fn view_kind(&self, id: ViewId) -> Option<ViewKind> {
        self.views
            .iter()
            .find(|view| view.id == id)
            .map(|view| view.kind)
    }

    /// Current layout tree.
    #[must_use]
    pub fn layout_tree(&self) -> &LayoutTree {
        &self.layout
    }

    /// Creates a typed view on `side` of the focused cell, assigns the next id
    /// and focuses it.
    pub fn create_view_with_kind(&mut self, kind: ViewKind, side: SplitSide) -> ViewId {
        let raw = self.next_view_id.max(1);
        let id = ViewId(raw);
        self.next_view_id = raw.saturating_add(1).max(1);
        let anchor = self
            .path
            .view
            .filter(|&view| self.contains_view(view))
            .or_else(|| self.layout.leaves().first().copied());
        let _ = self.layout.place_new(id, anchor, side);
        self.views.push(ViewFocus {
            id,
            active_pane: (kind == ViewKind::Chart).then_some(PRIMARY_PANE),
            kind,
        });
        self.reorder_views();
        self.focus_view(id);
        id
    }

    /// Moves a view next to `relative_to` (default: focused view or nearest
    /// neighbour) on `side` without changing focus.
    pub fn move_view_relative(
        &mut self,
        id: ViewId,
        side: SplitSide,
        relative_to: Option<LayoutAnchor>,
    ) -> Result<(), FocusError> {
        let anchor = match relative_to {
            Some(anchor) => anchor,
            None => LayoutAnchor::View(
                self.path
                    .view
                    .filter(|&view| view != id && self.contains_view(view))
                    .or_else(|| self.neighbour_of(id))
                    .ok_or(LayoutError::NoAnchor)?,
            ),
        };
        self.layout.move_relative_anchor(id, anchor, side)?;
        self.reorder_views();
        Ok(())
    }

    /// Sets the share of `id` inside its parent split.
    pub fn set_view_ratio(&mut self, id: ViewId, share: f32) -> Result<(), FocusError> {
        self.layout.set_ratio_for_view(id, share)?;
        Ok(())
    }

    /// Sets a split ratio from the two edge leaves across its separator.
    pub fn set_separator_ratio(
        &mut self,
        first_view: ViewId,
        second_view: ViewId,
        share: f32,
    ) -> Result<(), LayoutError> {
        self.layout
            .set_separator_ratio(first_view, second_view, share)
    }

    /// Share of `id` inside its parent split, if it has one.
    #[must_use]
    pub fn view_ratio(&self, id: ViewId) -> Option<f32> {
        self.layout.ratio_for_view(id)
    }

    pub(super) fn reorder_views(&mut self) {
        let order = self.layout.leaves();
        if order.len() != self.views.len() {
            return;
        }
        let mut ordered = Vec::with_capacity(self.views.len());
        for id in order {
            if let Some(view) = self.views.iter().find(|view| view.id == id) {
                ordered.push(*view);
            }
        }
        if ordered.len() == self.views.len() {
            self.views = ordered;
        }
    }

    fn neighbour_of(&self, id: ViewId) -> Option<ViewId> {
        let leaves = self.layout.leaves();
        let index = leaves.iter().position(|view| *view == id)?;
        if index > 0 {
            return leaves.get(index - 1).copied();
        }
        leaves.get(index + 1).copied()
    }
}

impl CoreState {
    /// Creates a typed view on `side` of the focused cell and focuses it.
    pub(crate) fn create_placed_view(&mut self, kind: ViewKind, side: SplitSide) -> ViewId {
        let id = self.focus.create_view_with_kind(kind, side);
        self.views.entry(id).or_default();
        self.layout_revision = self.layout_revision.wrapping_add(1);
        id
    }

    /// View type of an existing view.
    #[must_use]
    pub fn view_kind_for(&self, view: ViewId) -> Option<ViewKind> {
        self.focus.view_kind(view)
    }

    /// Current view layout tree.
    #[must_use]
    pub fn layout_tree(&self) -> &LayoutTree {
        self.focus.layout_tree()
    }

    /// Rendered view layout area in CSS px reported by the host, if any.
    #[must_use]
    pub fn layout_area_css(&self) -> Option<(f32, f32)> {
        self.layout_area_css
    }

    /// Records the rendered view layout area in CSS px.
    ///
    /// Headless callers have no pixel layout; the GUI reports the area so
    /// layout ratio commands can keep views above their minimum size.
    pub fn set_layout_area_css(&mut self, width: f32, height: f32) {
        self.layout_area_css =
            (width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0)
                .then_some((width, height));
    }

    /// Monotonic counter bumped when the view layout tree or ratios change.
    #[must_use]
    pub fn layout_revision(&self) -> u64 {
        self.layout_revision
    }

    /// Removes a view and applies deterministic focus fallback.
    ///
    /// # Errors
    ///
    /// [`FocusError::UnknownView`] when `id` does not exist.
    pub fn remove_view(&mut self, id: ViewId) -> Result<(), FocusError> {
        self.focus.remove_view(id)?;
        self.views.remove(&id);
        self.sync_remove_view(id);
        self.layout_revision = self.layout_revision.wrapping_add(1);
        Ok(())
    }

    /// Moves a view in layout order without changing its id or focus.
    ///
    /// # Errors
    ///
    /// [`FocusError::UnknownView`] when `id` does not exist.
    pub fn move_view(&mut self, id: ViewId, to_index: usize) -> Result<(), FocusError> {
        self.focus.move_view(id, to_index)?;
        self.layout_revision = self.layout_revision.wrapping_add(1);
        Ok(())
    }

    /// Moves a view next to a view, branch or root anchor (default focused or nearest view).
    pub(crate) fn move_view_relative(
        &mut self,
        id: ViewId,
        side: SplitSide,
        relative_to: Option<LayoutAnchor>,
    ) -> Result<(), FocusError> {
        self.focus.move_view_relative(id, side, relative_to)?;
        self.layout_revision = self.layout_revision.wrapping_add(1);
        Ok(())
    }

    /// Sets the share of a view inside its parent split.
    pub(crate) fn set_view_ratio(&mut self, id: ViewId, share: f32) -> Result<(), FocusError> {
        self.focus.set_view_ratio(id, share)?;
        self.layout_revision = self.layout_revision.wrapping_add(1);
        Ok(())
    }

    /// Sets a split ratio between the edge leaves across its separator.
    ///
    /// # Errors
    ///
    /// [`LayoutError`] when the separator split no longer matches or the
    /// ratio is outside `(0, 1)`.
    pub fn set_view_separator_ratio(
        &mut self,
        first_view: ViewId,
        second_view: ViewId,
        share: f32,
    ) -> Result<(), LayoutError> {
        self.focus
            .set_separator_ratio(first_view, second_view, share)?;
        self.layout_revision = self.layout_revision.wrapping_add(1);
        Ok(())
    }

    /// Share of a view inside its parent split, if it has one.
    #[must_use]
    pub fn view_ratio_for(&self, id: ViewId) -> Option<f32> {
        self.focus.view_ratio(id)
    }

    /// Immediate parent split branch id of a view, if any.
    #[must_use]
    pub fn view_branch_for(&self, view: ViewId) -> Option<BranchId> {
        self.focus.layout_tree().parent_branch(view)
    }

    /// Restores validated structural focus with deterministic fallback.
    ///
    /// Restored views start with empty content, so every restored view
    /// (including table views) is normalized to [`ViewKind::Empty`].
    pub fn restore_focus_snapshot(&mut self, snapshot: FocusSnapshot) {
        let mut cursors: BTreeMap<ViewId, CursorSettings> = BTreeMap::new();
        for view in &snapshot.views {
            cursors.entry(view.id).or_insert(view.cursor);
        }
        self.focus = FocusState::from_snapshot(snapshot);
        self.views = self
            .focus
            .view_ids()
            .map(|id| {
                let cursor = cursors.get(&id).copied().unwrap_or_default();
                (
                    id,
                    ViewContent {
                        cursor,
                        ..ViewContent::default()
                    },
                )
            })
            .collect();
        self.sync_groups.clear();
        self.layout_revision = self.layout_revision.wrapping_add(1);
    }
}
