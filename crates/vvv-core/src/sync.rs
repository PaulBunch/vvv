// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Explicit view synchronization groups, their axis scope and compatibility rules.

use crate::focus::ViewId;
use crate::{AxisKind, CoreState, KeyKind};

/// Which view axes a sync group propagates when a live engine viewport is recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncScope {
    /// Synchronize the horizontal X axis.
    pub x: bool,
    /// Synchronize the left value axis.
    pub left: bool,
    /// Synchronize the right value axis.
    pub right: bool,
}

impl SyncScope {
    /// No synchronized axes.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            x: false,
            left: false,
            right: false,
        }
    }

    /// Horizontal X axis only.
    #[must_use]
    pub const fn x_axis() -> Self {
        Self {
            x: true,
            left: false,
            right: false,
        }
    }

    /// Whether no axis is synchronized.
    #[must_use]
    pub const fn is_none(self) -> bool {
        !self.x && !self.left && !self.right
    }

    /// Comma-separated enabled axes (`x`, `left`, `right`) or `none`.
    #[must_use]
    pub fn axes_label(self) -> String {
        let mut axes = Vec::new();
        if self.x {
            axes.push("x");
        }
        if self.left {
            axes.push("left");
        }
        if self.right {
            axes.push("right");
        }
        if axes.is_empty() {
            "none".to_string()
        } else {
            axes.join(",")
        }
    }
}

impl Default for SyncScope {
    fn default() -> Self {
        Self::x_axis()
    }
}

/// One explicit view synchronization group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncGroup {
    /// Member views in group order.
    pub members: Vec<ViewId>,
    /// Axes propagated from the source view to the other members.
    pub scope: SyncScope,
}

impl SyncGroup {
    /// Whether `view` belongs to this group.
    #[must_use]
    pub fn contains(&self, view: ViewId) -> bool {
        self.members.contains(&view)
    }
}

/// Result of detaching one view after a data change made its group incompatible.
pub(crate) struct SyncDetach {
    pub(crate) reason: String,
    pub(crate) dissolved: bool,
}

impl SyncDetach {
    pub(crate) fn message(&self, view: ViewId) -> String {
        let mut text = format!(
            "; sync: view {view} detached from sync group ({})",
            self.reason
        );
        if self.dissolved {
            text.push_str("; sync group dissolved");
        }
        text
    }
}

struct ViewSyncDomain {
    kind: AxisKind,
    key: KeyKind,
    x_min: f64,
    x_max: f64,
}

impl CoreState {
    /// Current explicit sync groups.
    #[must_use]
    pub fn sync_groups(&self) -> &[SyncGroup] {
        &self.sync_groups
    }

    /// Sync group containing `view`, if any.
    #[must_use]
    pub fn sync_group_for(&self, view: ViewId) -> Option<&SyncGroup> {
        self.sync_groups.iter().find(|group| group.contains(view))
    }

    /// Effective synchronization scope of a view: its group's scope, or none
    /// when the view is not in an explicit sync group.
    #[must_use]
    pub fn view_sync_scope_for(&self, view: ViewId) -> SyncScope {
        self.sync_group_for(view)
            .map_or_else(SyncScope::none, |group| group.scope)
    }

    /// Replaces the synchronization scope of the group containing `view`.
    pub fn set_view_sync_scope_for(&mut self, view: ViewId, scope: SyncScope) {
        if let Some(group) = self
            .sync_groups
            .iter_mut()
            .find(|group| group.contains(view))
        {
            group.scope = scope;
        }
    }

    /// Validates that `views` can form one explicit sync group.
    pub(crate) fn validate_sync_views(&self, views: &[ViewId]) -> Result<(), String> {
        let Some((first_id, rest)) = views.split_first() else {
            return Err("no views selected".to_string());
        };
        let first = self.view_sync_domain(*first_id)?;
        let mut overlap_min = first.x_min;
        let mut overlap_max = first.x_max;
        for view in rest {
            let domain = self.view_sync_domain(*view)?;
            if domain.kind != first.kind {
                return Err(format!(
                    "incompatible X axis kinds: view {first_id} is {}, view {view} is {}",
                    first.kind.as_str(),
                    domain.kind.as_str()
                ));
            }
            if domain.key != first.key {
                return Err(format!(
                    "incompatible X domain keys: view {first_id} is {}, view {view} is {}",
                    key_label(first.key),
                    key_label(domain.key)
                ));
            }
            overlap_min = overlap_min.max(domain.x_min);
            overlap_max = overlap_max.min(domain.x_max);
        }
        if overlap_min > overlap_max {
            return Err("X data ranges do not intersect".to_string());
        }
        Ok(())
    }

    /// Creates or replaces the explicit sync group formed by `views`.
    ///
    /// `views` must already be validated by [`Self::validate_sync_views`].
    pub(crate) fn sync_enable_views(&mut self, views: &[ViewId], scope: SyncScope) {
        self.detach_views_from_groups(views);
        self.sync_groups.push(SyncGroup {
            members: views.to_vec(),
            scope,
        });
        self.sort_sync_groups();
    }

    /// Removes `views` from any sync groups; groups below two members dissolve.
    pub(crate) fn sync_disable_views(&mut self, views: &[ViewId]) {
        self.detach_views_from_groups(views);
    }

    /// Removes a closed view from its sync group.
    pub(crate) fn sync_remove_view(&mut self, view: ViewId) {
        self.detach_views_from_groups(&[view]);
    }

    /// Revalidates the group containing `view` after a data mutation changed it.
    ///
    /// When the changed view is no longer compatible, only that view is detached;
    /// a group left with fewer than two members dissolves. The remaining members
    /// keep their group. A detached view never rejoins automatically.
    pub(crate) fn sync_revalidate_view(&mut self, view: ViewId) -> Option<SyncDetach> {
        let index = self
            .sync_groups
            .iter()
            .position(|group| group.contains(view))?;
        let members = self.sync_groups[index].members.clone();
        let reason = match self.validate_sync_views(&members) {
            Ok(()) => return None,
            Err(reason) => reason,
        };
        let group = self.sync_groups.get_mut(index)?;
        group.members.retain(|member| *member != view);
        let dissolved = group.members.len() < 2;
        if dissolved {
            self.sync_groups.remove(index);
        } else {
            self.sort_sync_groups();
        }
        Some(SyncDetach { reason, dissolved })
    }

    fn detach_views_from_groups(&mut self, views: &[ViewId]) {
        for group in &mut self.sync_groups {
            group.members.retain(|member| !views.contains(member));
        }
        self.sync_groups.retain(|group| group.members.len() >= 2);
        self.sort_sync_groups();
    }

    fn sort_sync_groups(&mut self) {
        self.sync_groups.sort_by_key(|group| {
            group
                .members
                .iter()
                .map(|view| view.get())
                .min()
                .unwrap_or(u32::MAX)
        });
    }

    fn view_sync_domain(&self, view: ViewId) -> Result<ViewSyncDomain, String> {
        let content = self
            .content(view)
            .ok_or_else(|| format!("unknown view `{view}`"))?;
        if content.series.is_empty() || content.data.series.is_empty() {
            return Err(format!("view {view} has no series"));
        }
        let mut kind = None;
        let mut key = None;
        let mut bounds: Option<(f64, f64)> = None;
        for named in &content.data.series {
            let series = &named.series;
            let series_kind = series.axis_kind();
            let series_key = series.domain_key();
            match (kind, key) {
                (None, None) => {
                    kind = Some(series_kind);
                    key = Some(series_key);
                }
                (Some(current_kind), Some(current_key))
                    if current_kind == series_kind && current_key == series_key => {}
                _ => return Err(format!("view {view} has mixed X axis kinds")),
            }
            if let Some(domain) = series.bounds() {
                bounds = Some(match bounds {
                    None => (domain.x_min, domain.x_max),
                    Some((min, max)) => (min.min(domain.x_min), max.max(domain.x_max)),
                });
            }
        }
        let (Some(kind), Some(key)) = (kind, key) else {
            return Err(format!("view {view} has no X data domain"));
        };
        if kind == AxisKind::Categorical || key == KeyKind::Category {
            return Err(format!(
                "view {view} has a categorical X axis; categorical synchronization is not supported"
            ));
        }
        let Some((x_min, x_max)) = bounds else {
            return Err(format!("view {view} has no X data domain"));
        };
        if !x_min.is_finite() || !x_max.is_finite() || x_min > x_max {
            return Err(format!("view {view} has no defined X data domain"));
        }
        Ok(ViewSyncDomain {
            kind,
            key,
            x_min,
            x_max,
        })
    }
}

fn key_label(key: KeyKind) -> &'static str {
    match key {
        KeyKind::Number => "number",
        KeyKind::Timestamp => "timestamp",
        KeyKind::Category => "category",
    }
}
