// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Core annotations mapped to plot rules and logical anchor resolution.

use ferrochart_core::Error;
use ferrochart_core::frame::LineDash;
use ferrochart_core::geom::Css;
use ferrochart_plot::{AxisId, RuleLabelPlace, RuleOptions};
use vvv_core::{Anchor, Annotation, YAxis};

use super::PlotView;

impl PlotView {
    /// Maps `annotations` to plot rules when the annotation or data revision
    /// changes. Viewport changes do not rebuild them.
    ///
    /// Returns whether the rules were rebuilt.
    ///
    /// # Errors
    ///
    /// A [`ferrochart_core::Error`] if the plot rejects a rule.
    pub fn apply_annotations(
        &mut self,
        annotations: &[Annotation],
        revision: u64,
        data_revision: u64,
    ) -> Result<bool, Error> {
        if self.annotations_revision == Some((revision, data_revision)) {
            return Ok(false);
        }

        let rules: Vec<RuleOptions> = annotations
            .iter()
            .filter_map(|annotation| self.rule_for(annotation))
            .collect();
        self.remove_annotation_rules();
        for rule in rules {
            let id = self.plot.add_rule(rule)?;
            self.rules.push(id);
        }
        self.annotations_revision = Some((revision, data_revision));
        Ok(true)
    }

    pub(super) fn rule_for(&self, annotation: &Annotation) -> Option<RuleOptions> {
        let style = RuleOptions {
            color: Some(crate::theme::GRUVBOX_DARK.annotation),
            line_width: Css(1.0),
            line_style: LineDash::Solid,
            label_bg: true,
            // Labels live inside the plot, pressed to the graph side of their
            // axis, so they never widen the axis gutter or cover tick labels.
            label_place: RuleLabelPlace::Inside,
            ..RuleOptions::default()
        };
        match annotation {
            Annotation::VerticalLine { x, label } => Some(RuleOptions {
                axis: AxisId::X,
                value: resolve_anchor(x, &self.categories, self.x_scale)?,
                label: label.clone(),
                ..style
            }),
            Annotation::HorizontalLine { y, axis, label, .. } => Some(RuleOptions {
                axis: match axis {
                    YAxis::Left => AxisId::Left,
                    YAxis::Right => AxisId::Right,
                },
                value: *y,
                label: label.clone(),
                ..style
            }),
            Annotation::Zone { x1, x2, label } => {
                let first = resolve_anchor(x1, &self.categories, self.x_scale)?;
                let second = resolve_anchor(x2, &self.categories, self.x_scale)?;
                Some(RuleOptions {
                    axis: AxisId::X,
                    value: first.min(second),
                    to: Some(first.max(second)),
                    label: label.clone(),
                    // A zone label is plain text in the zone colour, so it
                    // reads on the tinted band without a plate.
                    label_bg: false,
                    ..style
                })
            }
        }
    }

    pub(super) fn remove_annotation_rules(&mut self) {
        for id in self.rules.drain(..) {
            let _ = self.plot.remove_rule(id);
        }
    }
}

/// Resolves a logical anchor to plot-axis units.
///
/// Category keys become the current slot center, so prepending history shifts
/// the slot without changing the persisted key.
pub(super) fn resolve_anchor(anchor: &Anchor, categories: &[String], x_scale: f64) -> Option<f64> {
    match anchor {
        Anchor::Continuous(x) => Some(x * x_scale),
        Anchor::Timestamp(timestamp) => Some(*timestamp as f64 * x_scale),
        Anchor::Category(key) => categories
            .iter()
            .position(|category| category == key)
            .map(|index| index as f64 + 0.5),
    }
}
