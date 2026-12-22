// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Structural session focus: focus path, stable view ids and transient
//! keyboard focus.
//!
//! In 0.1.0 the `Session panel -> Tab group -> Tab` containers are implicit
//! singletons, so the path collapses to the active [`ViewId`] plus its optional
//! chart pane. Each view still remembers its own active pane, and the
//! activation history drives deterministic close fallback. Keyboard focus is
//! transient UI state and never changes the structural focus path.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::layout::{LayoutError, LayoutTree, Orientation, ViewKind};
use crate::state::SplitSide;
use crate::{CoreState, CursorSettings};

mod layout;

/// Primary chart pane id (the first pane) of an OHLC view.
pub const PRIMARY_PANE: PaneId = PaneId(1);

/// Volume pane id of an OHLC view with volume shown in a pane.
pub const VOLUME_PANE: PaneId = PaneId(2);

/// Stable session-scoped numeric Chart pane id (`1`, `2`, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PaneId(u32);

impl PaneId {
    /// Builds a valid pane id; ids start at `1`.
    #[must_use]
    pub const fn new(raw: u32) -> Option<Self> {
        if raw == 0 { None } else { Some(Self(raw)) }
    }

    /// Returns the numeric id.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// Parses a bare positive decimal id.
    ///
    /// # Errors
    ///
    /// [`FocusError::InvalidPaneSelector`] for empty, signed, non-digit,
    /// overflowing or zero values.
    pub fn parse(raw: &str) -> Result<Self, FocusError> {
        if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(FocusError::InvalidPaneSelector(raw.to_string()));
        }
        let value = raw
            .parse::<u32>()
            .map_err(|_| FocusError::InvalidPaneSelector(raw.to_string()))?;
        Self::new(value).ok_or_else(|| FocusError::InvalidPaneSelector(raw.to_string()))
    }
}

impl fmt::Display for PaneId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for PaneId {
    type Err = FocusError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

/// Stable session-scoped numeric View id (`1`, `2`, ...).
///
/// Assigned when a view is created, unchanged by move/reorder, persisted with
/// the session and never reused within a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ViewId(u32);

impl ViewId {
    /// Builds a valid view id; zero is not a valid id.
    #[must_use]
    pub const fn new(raw: u32) -> Option<Self> {
        if raw == 0 { None } else { Some(Self(raw)) }
    }

    /// Returns the numeric id.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// Parses a bare positive decimal id, the value of the `view=` selector.
    ///
    /// # Errors
    ///
    /// [`FocusError::InvalidViewSelector`] for empty, signed, non-digit,
    /// overflowing or zero values.
    pub fn parse(raw: &str) -> Result<Self, FocusError> {
        if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(FocusError::InvalidViewSelector(raw.to_string()));
        }
        let value = raw
            .parse::<u32>()
            .map_err(|_| FocusError::InvalidViewSelector(raw.to_string()))?;
        Self::new(value).ok_or_else(|| FocusError::InvalidViewSelector(raw.to_string()))
    }
}

impl fmt::Display for ViewId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for ViewId {
    type Err = FocusError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

/// Error from focus path operations and `view=` resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusError {
    /// A command without a selector needs a focused view, but none exists.
    NoFocusedView,
    /// The `view=` value is not a simple positive numeric id.
    InvalidViewSelector(String),
    /// A pane reference is not a simple positive numeric id.
    InvalidPaneSelector(String),
    /// The id does not name an existing view; there is no focused fallback.
    UnknownView(ViewId),
    /// A layout tree operation failed.
    Layout(LayoutError),
}

impl fmt::Display for FocusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFocusedView => write!(f, "no focused view"),
            Self::InvalidViewSelector(raw) => write!(
                f,
                "invalid view selector `{raw}`; expected a positive numeric view id"
            ),
            Self::InvalidPaneSelector(raw) => write!(
                f,
                "invalid pane selector `{raw}`; expected a positive numeric pane id"
            ),
            Self::UnknownView(id) => write!(f, "unknown view `{id}`"),
            Self::Layout(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for FocusError {}

impl From<LayoutError> for FocusError {
    fn from(error: LayoutError) -> Self {
        Self::Layout(error)
    }
}

/// Structural focus path in the 0.1.0 collapsed hierarchy.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FocusPath {
    /// Active view (the implicit tab in 0.1.0), if any.
    pub view: Option<ViewId>,
    /// Active chart pane inside an OHLC view; absent for generic/table views.
    pub pane: Option<PaneId>,
}

impl FocusPath {
    /// Formats compact focus display tokens as flat `key:value` pairs.
    ///
    /// Display keys are one/two letters (`pl` panel, `g` group, `v` view, `p`
    /// pane); command selectors keep their full `key=value` form. Only levels
    /// necessary for addressing are emitted: in 0.1.0 that is `v:<id>`, plus
    /// `p:<id>` for a non-primary pane. `pl:`/`g:` are reserved for Stage 4.
    /// An empty path has no coordinates.
    #[must_use]
    pub fn coordinates(&self) -> String {
        let Some(view) = self.view else {
            return String::new();
        };
        let mut out = format!("v:{}", view.get());
        if let Some(pane) = self.pane.filter(|&pane| pane != PRIMARY_PANE) {
            out.push_str(&format!(" p:{}", pane.get()));
        }
        out
    }
}

/// One view's remembered focus child for the persistence format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewFocusSnapshot {
    /// Stable view id.
    pub id: ViewId,
    /// Remembered active chart pane of the view.
    #[serde(default)]
    pub active_pane: Option<PaneId>,
    /// View type (`empty`, `plot` or `chart`); restored views start empty.
    #[serde(default)]
    pub kind: ViewKind,
    /// Remembered cursor settings; legacy snapshots default to `off`.
    #[serde(default)]
    pub cursor: CursorSettings,
}

/// Serializable structural focus state for the future session format.
///
/// Transient keyboard focus, open command bar/modal/picker state and runtime UI
/// handles are deliberately not part of this snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FocusSnapshot {
    /// Next id to assign; persisted so ids are never reused after restore.
    pub next_view_id: u32,
    /// Existing views in layout order with remembered active panes.
    pub views: Vec<ViewFocusSnapshot>,
    /// Authoritative focus path.
    pub active: FocusPath,
    /// Activation history, most recent first.
    pub mru: Vec<ViewId>,
    /// Layout tree; absent in legacy snapshots falls back to a linear layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutTree>,
}

impl Default for FocusSnapshot {
    fn default() -> Self {
        Self {
            next_view_id: 1,
            views: Vec::new(),
            active: FocusPath::default(),
            mru: Vec::new(),
            layout: None,
        }
    }
}

/// Single session-level structural focus state.
///
/// The implicit session panel, tab group and tab remember the active view
/// through [`FocusPath::view`]; every view remembers its active chart pane in
/// `views`.
#[derive(Debug, Clone, PartialEq)]
pub struct FocusState {
    next_view_id: u32,
    views: Vec<ViewFocus>,
    path: FocusPath,
    mru: Vec<ViewId>,
    layout: LayoutTree,
}

impl Default for FocusState {
    fn default() -> Self {
        Self {
            next_view_id: 1,
            views: Vec::new(),
            path: FocusPath::default(),
            mru: Vec::new(),
            layout: LayoutTree::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewFocus {
    id: ViewId,
    active_pane: Option<PaneId>,
    kind: ViewKind,
}

impl FocusState {
    /// Creates an empty focus state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The authoritative structural focus path.
    #[must_use]
    pub fn path(&self) -> &FocusPath {
        &self.path
    }

    /// The focused view, if any.
    #[must_use]
    pub const fn focused_view(&self) -> Option<ViewId> {
        self.path.view
    }

    /// The active chart pane of the focused view, if any.
    #[must_use]
    pub const fn active_pane(&self) -> Option<PaneId> {
        self.path.pane
    }

    /// The pane a view remembers as active, whether or not it is focused.
    #[must_use]
    pub fn active_pane_for(&self, view: ViewId) -> Option<PaneId> {
        self.views
            .iter()
            .find(|entry| entry.id == view)
            .and_then(|entry| entry.active_pane)
    }

    /// Existing views in layout order.
    pub fn view_ids(&self) -> impl Iterator<Item = ViewId> + '_ {
        self.views.iter().map(|view| view.id)
    }

    /// Whether `id` names an existing view.
    #[must_use]
    pub fn contains_view(&self, id: ViewId) -> bool {
        self.views.iter().any(|view| view.id == id)
    }

    /// The next id that [`create_view`](Self::create_view) will assign.
    #[must_use]
    pub const fn next_view_id(&self) -> u32 {
        self.next_view_id
    }

    /// Activation history, most recent first.
    #[must_use]
    pub fn mru(&self) -> &[ViewId] {
        &self.mru
    }

    /// Creates a view, assigns the next id and focuses it.
    ///
    /// Ids are monotonically assigned and never reused within the session.
    pub fn create_view(&mut self) -> ViewId {
        self.create_view_with_kind(ViewKind::Empty, SplitSide::Right)
    }

    /// Ensures a focused view exists, creating the root view when empty.
    pub fn ensure_focused_view(&mut self) -> ViewId {
        if let Some(id) = self.path.view.filter(|&id| self.contains_view(id)) {
            return id;
        }
        let fallback = self
            .mru
            .iter()
            .copied()
            .find(|&id| self.contains_view(id))
            .or_else(|| self.views.first().map(|view| view.id));
        if let Some(id) = fallback {
            self.focus_view(id);
            return id;
        }
        self.create_view()
    }

    /// Activates `id` as the user or a documented activation command would.
    ///
    /// # Errors
    ///
    /// [`FocusError::UnknownView`] when `id` does not exist; state is unchanged.
    pub fn activate_view(&mut self, id: ViewId) -> Result<(), FocusError> {
        if !self.contains_view(id) {
            return Err(FocusError::UnknownView(id));
        }
        self.focus_view(id);
        Ok(())
    }

    /// Removes `id` and applies deterministic fallback when it was focused.
    ///
    /// The fallback is the last active remaining view (MRU), then the right
    /// neighbour, then the left neighbour, or no focus when no views remain.
    ///
    /// # Errors
    ///
    /// [`FocusError::UnknownView`] when `id` does not exist.
    pub fn remove_view(&mut self, id: ViewId) -> Result<(), FocusError> {
        let Some(index) = self.views.iter().position(|view| view.id == id) else {
            return Err(FocusError::UnknownView(id));
        };
        self.layout.remove(id)?;
        self.views.remove(index);
        self.mru.retain(|&view| view != id);
        self.reorder_views();
        if self.path.view != Some(id) {
            return Ok(());
        }
        let fallback = self
            .mru
            .iter()
            .copied()
            .find(|&view| self.contains_view(view))
            .or_else(|| self.views.get(index).map(|view| view.id))
            .or_else(|| {
                index
                    .checked_sub(1)
                    .and_then(|left| self.views.get(left))
                    .map(|view| view.id)
            });
        if let Some(target) = fallback {
            self.focus_view(target);
        } else {
            self.path = FocusPath::default();
        }
        Ok(())
    }

    /// Moves a view to `to_index` in layout order without changing its id or
    /// focus.
    ///
    /// # Errors
    ///
    /// [`FocusError::UnknownView`] when `id` does not exist.
    pub fn move_view(&mut self, id: ViewId, to_index: usize) -> Result<(), FocusError> {
        self.layout.move_to_index(id, to_index)?;
        self.reorder_views();
        Ok(())
    }

    /// Sets a view's kind and keeps its remembered active pane consistent.
    ///
    /// A chart view needs the primary pane; plot, empty and table views have none.
    ///
    /// # Errors
    ///
    /// [`FocusError::UnknownView`] when `id` does not exist.
    pub fn set_view_kind(&mut self, id: ViewId, kind: ViewKind) -> Result<(), FocusError> {
        let focused = self.path.view == Some(id);
        let Some(view) = self.views.iter_mut().find(|view| view.id == id) else {
            return Err(FocusError::UnknownView(id));
        };
        view.kind = kind;
        if kind == ViewKind::Chart {
            if view.active_pane.is_none() {
                view.active_pane = Some(PRIMARY_PANE);
            }
        } else {
            view.active_pane = None;
        }
        let pane = view.active_pane;
        if focused {
            self.path.pane = pane;
        }
        Ok(())
    }

    /// Sets the remembered active chart pane of a view.
    ///
    /// # Errors
    ///
    /// [`FocusError::UnknownView`] when `id` does not exist.
    pub fn set_view_active_pane(
        &mut self,
        id: ViewId,
        pane: Option<PaneId>,
    ) -> Result<(), FocusError> {
        let pane = normalize_pane(pane);
        let focused = self.path.view == Some(id);
        let Some(view) = self.views.iter_mut().find(|view| view.id == id) else {
            return Err(FocusError::UnknownView(id));
        };
        view.active_pane = pane;
        if focused {
            self.path.pane = pane;
        }
        Ok(())
    }

    /// Resolves the single `view=<id>` selector (or the focused view when
    /// `selector` is `None`) without changing focus.
    ///
    /// An explicit selector never falls back to the focused view; an unknown
    /// id is an error.
    ///
    /// # Errors
    ///
    /// [`FocusError::NoFocusedView`] for `None` without a focused view,
    /// [`FocusError::InvalidViewSelector`] for a malformed value, or
    /// [`FocusError::UnknownView`] for a missing id.
    pub fn resolve_view(&self, selector: Option<&str>) -> Result<ViewId, FocusError> {
        match selector {
            None => self.path.view.ok_or(FocusError::NoFocusedView),
            Some(raw) => {
                let id = ViewId::parse(raw)?;
                if self.contains_view(id) {
                    Ok(id)
                } else {
                    Err(FocusError::UnknownView(id))
                }
            }
        }
    }

    /// Compact focus coordinates (`v:1`, plus `p:<id>` for a non-primary pane).
    #[must_use]
    pub fn coordinates(&self) -> String {
        self.path.coordinates()
    }

    /// Captures the structural focus state for session persistence.
    #[must_use]
    pub fn snapshot(&self) -> FocusSnapshot {
        FocusSnapshot {
            next_view_id: self.next_view_id,
            views: self
                .views
                .iter()
                .map(|view| ViewFocusSnapshot {
                    id: view.id,
                    active_pane: view.active_pane,
                    kind: view.kind,
                    cursor: CursorSettings::default(),
                })
                .collect(),
            active: self.path.clone(),
            mru: self.mru.clone(),
            layout: (!self.layout.is_empty()).then(|| self.layout.clone()),
        }
    }

    /// Restores structural focus with deterministic validation and fallback.
    ///
    /// Duplicate or zero view ids and dangling MRU entries are dropped. A
    /// missing focused target falls back to the MRU, then the first available
    /// view, then no focus. The next id stays above every existing id.
    #[must_use]
    pub fn from_snapshot(snapshot: FocusSnapshot) -> Self {
        let mut views: Vec<ViewFocus> = Vec::new();
        for record in snapshot.views {
            if record.id.get() == 0 || views.iter().any(|view| view.id == record.id) {
                continue;
            }
            // Restored views have no series yet, so their kind is Empty.
            views.push(ViewFocus {
                id: record.id,
                active_pane: normalize_pane(record.active_pane),
                kind: ViewKind::Empty,
            });
        }
        let ids: Vec<ViewId> = views.iter().map(|view| view.id).collect();
        let layout = match snapshot.layout {
            Some(mut tree) => {
                tree.normalize_branches();
                if tree.is_valid()
                    && tree.leaves().len() == ids.len()
                    && tree.leaves().iter().all(|id| ids.contains(id))
                {
                    tree
                } else {
                    LayoutTree::from_linear(&ids, Orientation::Horizontal)
                }
            }
            None => LayoutTree::from_linear(&ids, Orientation::Horizontal),
        };
        let order = layout.leaves();
        let mut ordered = Vec::with_capacity(views.len());
        for id in order {
            if let Some(view) = views.iter().find(|view| view.id == id) {
                ordered.push(*view);
            }
        }
        views = ordered;
        let max_id = views.iter().map(|view| view.id.get()).max().unwrap_or(0);
        let next_view_id = snapshot.next_view_id.max(max_id.saturating_add(1)).max(1);
        let mut mru: Vec<ViewId> = Vec::new();
        for id in snapshot.mru {
            if views.iter().any(|view| view.id == id) && !mru.contains(&id) {
                mru.push(id);
            }
        }
        let active_view = snapshot
            .active
            .view
            .filter(|id| views.iter().any(|view| view.id == *id));
        let target = active_view
            .or_else(|| mru.first().copied())
            .or_else(|| views.first().map(|view| view.id));
        let mut state = Self {
            next_view_id,
            views,
            path: FocusPath::default(),
            mru,
            layout,
        };
        if let Some(id) = target {
            let explicit_pane = if active_view == Some(id) {
                normalize_pane(snapshot.active.pane)
            } else {
                None
            };
            let remembered = state
                .views
                .iter()
                .find(|view| view.id == id)
                .and_then(|view| view.active_pane);
            let pane = explicit_pane.or(remembered);
            if let Some(view) = state.views.iter_mut().find(|view| view.id == id) {
                view.active_pane = pane;
            }
            state.path = FocusPath {
                view: Some(id),
                pane,
            };
            state.touch_mru(id);
        }
        state
    }

    fn focus_view(&mut self, id: ViewId) {
        let pane = self
            .views
            .iter()
            .find(|view| view.id == id)
            .and_then(|view| view.active_pane);
        self.path = FocusPath {
            view: Some(id),
            pane,
        };
        self.touch_mru(id);
    }

    fn touch_mru(&mut self, id: ViewId) {
        self.mru.retain(|&view| view != id);
        self.mru.insert(0, id);
    }
}

/// Transient owner of keyboard input, separate from the structural focus path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyboardFocus {
    /// Chart canvas.
    #[default]
    Chart,
    /// Focused table view or its search field.
    Table,
    /// In-GUI `:` command bar.
    CommandBar,
    /// Picker / search overlay.
    Picker,
    /// Modal dialog.
    Modal,
}

impl CoreState {
    /// Structural focus state.
    #[must_use]
    pub fn focus_state(&self) -> &FocusState {
        &self.focus
    }

    /// The authoritative focus path.
    #[must_use]
    pub fn focus_path(&self) -> &FocusPath {
        self.focus.path()
    }

    /// Compact focus coordinates for the status bar and command bar.
    ///
    /// A chart view with several panes always shows the focused pane, even
    /// when it is the primary pane; a single-pane view keeps the short form.
    #[must_use]
    pub fn focus_coordinates(&self) -> String {
        let Some(view) = self.focus.path().view else {
            return String::new();
        };
        let panes = self.view_panes(view);
        if panes.len() <= 1 {
            return self.focus.coordinates();
        }
        let active = self
            .focus
            .path()
            .pane
            .filter(|pane| panes.contains(pane))
            .unwrap_or(PRIMARY_PANE);
        format!("v:{} p:{}", view.get(), active.get())
    }

    /// Full-key focus coordinates for the `status` report.
    ///
    /// Uses the same necessary levels as [`Self::focus_coordinates`] but keeps
    /// the complete selector names (`view:<id>`, `pane:<id>`).
    #[must_use]
    pub fn focus_coordinates_full(&self) -> String {
        let Some(view) = self.focus.path().view else {
            return String::new();
        };
        let panes = self.view_panes(view);
        let mut out = format!("view:{}", view.get());
        let pane = if panes.len() > 1 {
            Some(
                self.focus
                    .path()
                    .pane
                    .filter(|pane| panes.contains(pane))
                    .unwrap_or(PRIMARY_PANE),
            )
        } else {
            self.focus.path().pane.filter(|pane| *pane != PRIMARY_PANE)
        };
        if let Some(pane) = pane {
            out.push_str(&format!(" pane:{}", pane.get()));
        }
        out
    }

    /// Resolves `view=<id>` (or the focused view) without changing focus.
    ///
    /// # Errors
    ///
    /// See [`FocusState::resolve_view`].
    pub fn resolve_view(&self, selector: Option<&str>) -> Result<ViewId, FocusError> {
        self.focus.resolve_view(selector)
    }

    /// Creates an empty view, assigns its stable id and focuses it.
    pub fn create_view(&mut self) -> ViewId {
        self.create_placed_view(ViewKind::Empty, SplitSide::Right)
    }

    /// Activates a view as user interaction or an activation command would.
    ///
    /// # Errors
    ///
    /// [`FocusError::UnknownView`] when `id` does not exist.
    pub fn activate_view(&mut self, id: ViewId) -> Result<(), FocusError> {
        self.focus.activate_view(id)
    }

    /// Sets a view's kind and keeps its remembered active pane consistent.
    ///
    /// # Errors
    ///
    /// [`FocusError::UnknownView`] when `id` does not exist.
    pub fn set_view_kind(&mut self, id: ViewId, kind: ViewKind) -> Result<(), FocusError> {
        self.focus.set_view_kind(id, kind)
    }

    /// Sets a view's remembered active chart pane.
    ///
    /// # Errors
    ///
    /// [`FocusError::UnknownView`] when `id` does not exist.
    pub fn set_view_active_pane(
        &mut self,
        id: ViewId,
        pane: Option<PaneId>,
    ) -> Result<(), FocusError> {
        self.focus.set_view_active_pane(id, pane)
    }

    /// Captures structural focus and per-view cursor settings for persistence.
    #[must_use]
    pub fn focus_snapshot(&self) -> FocusSnapshot {
        let mut snapshot = self.focus.snapshot();
        for view in &mut snapshot.views {
            if let Some(content) = self.views.get(&view.id) {
                view.cursor = content.cursor;
            }
        }
        snapshot
    }

    /// Current transient keyboard focus owner.
    #[must_use]
    pub const fn keyboard_focus(&self) -> KeyboardFocus {
        self.keyboard_focus
    }

    /// Sets the transient keyboard focus directly.
    pub fn set_keyboard_focus(&mut self, focus: KeyboardFocus) {
        self.keyboard_focus = focus;
    }

    /// Moves transient keyboard focus into `focus`, remembering the previous
    /// owner for [`restore_keyboard_focus`](Self::restore_keyboard_focus).
    pub fn enter_keyboard_focus(&mut self, focus: KeyboardFocus) {
        self.keyboard_focus_return.push(self.keyboard_focus);
        self.keyboard_focus = focus;
    }

    /// Restores the keyboard focus owner saved by the last
    /// [`enter_keyboard_focus`](Self::enter_keyboard_focus).
    pub fn restore_keyboard_focus(&mut self) {
        if let Some(previous) = self.keyboard_focus_return.pop() {
            self.keyboard_focus = previous;
        }
    }
}

fn normalize_pane(pane: Option<PaneId>) -> Option<PaneId> {
    pane.filter(|pane| pane.get() != 0)
}

#[cfg(test)]
mod tests;
