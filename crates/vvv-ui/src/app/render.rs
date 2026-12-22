// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Chart panel: per-view cached textures or GPU blits, core viewport sync,
//! and the translation of this frame's `egui` events into engine input.

use std::collections::BTreeMap;

use eframe::egui;
use eframe::egui_wgpu;

use ferrochart_core::interaction::{Button, CursorIcon, InputEvent};

use vvv_chart::Backend;
use vvv_chart::theme::GRUVBOX_DARK;
use vvv_core::{
    CoreState, LayoutRect, Orientation, PaneId, VIEW_SEPARATOR_CSS, VIEW_SEPARATOR_HIT_CSS, ViewId,
    ViewKind,
};

use crate::theme;

use super::id_badges::{id_badges, paint_id_badges};
use super::input::apply_cursor;
use super::{SeparatorDrag, ViewSurface, VvvApp};

/// Inputs one view's cached chart texture was rendered from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RenderState {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) generation: u64,
    pub(super) data_generation: u64,
    pub(super) presentation_revision: u64,
    pub(super) viewport_revision: u64,
    pub(super) annotations_generation: u64,
}

/// One separator between two adjacent views, mapped to screen coordinates.
#[derive(Debug, Clone, Copy)]
pub(super) struct ViewSeparator {
    pub(super) orientation: Orientation,
    pub(super) rect: egui::Rect,
    pub(super) area: egui::Rect,
    pub(super) first_view: ViewId,
    pub(super) second_view: ViewId,
}

fn to_layout_rect(rect: egui::Rect) -> LayoutRect {
    LayoutRect {
        x: rect.left(),
        y: rect.top(),
        width: rect.width(),
        height: rect.height(),
    }
}

fn from_layout_rect(rect: LayoutRect) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(rect.x, rect.y),
        egui::vec2(rect.width, rect.height),
    )
}

/// Screen rects of the existing views in layout-tree order.
pub(super) fn view_rects(core: &CoreState, rect: egui::Rect) -> Vec<(ViewId, egui::Rect)> {
    core.layout_tree()
        .leaf_rects(to_layout_rect(rect), VIEW_SEPARATOR_CSS)
        .into_iter()
        .map(|leaf| (leaf.view, from_layout_rect(leaf.rect)))
        .collect()
}

/// Separator strips between adjacent views.
pub(super) fn view_separators(core: &CoreState, rect: egui::Rect) -> Vec<ViewSeparator> {
    core.layout_tree()
        .separators(to_layout_rect(rect), VIEW_SEPARATOR_CSS)
        .into_iter()
        .map(|separator| ViewSeparator {
            orientation: separator.orientation,
            rect: from_layout_rect(separator.rect),
            area: from_layout_rect(separator.area),
            first_view: separator.first_view,
            second_view: separator.second_view,
        })
        .collect()
}

pub(super) fn rects_area(rects: &[(ViewId, egui::Rect)]) -> Option<egui::Rect> {
    rects
        .iter()
        .map(|(_, rect)| *rect)
        .reduce(|a, b| a.union(b))
}

fn separator_hit_rect(separator: &ViewSeparator) -> egui::Rect {
    match separator.orientation {
        Orientation::Horizontal => egui::Rect::from_min_max(
            egui::pos2(
                separator.rect.left() - VIEW_SEPARATOR_HIT_CSS,
                separator.rect.top(),
            ),
            egui::pos2(
                separator.rect.right() + VIEW_SEPARATOR_HIT_CSS,
                separator.rect.bottom(),
            ),
        ),
        Orientation::Vertical => egui::Rect::from_min_max(
            egui::pos2(
                separator.rect.left(),
                separator.rect.top() - VIEW_SEPARATOR_HIT_CSS,
            ),
            egui::pos2(
                separator.rect.right(),
                separator.rect.bottom() + VIEW_SEPARATOR_HIT_CSS,
            ),
        ),
    }
}

/// The separator under `pos`, preferring the nearest center line.
pub(super) fn separator_at(separators: &[ViewSeparator], pos: egui::Pos2) -> Option<ViewSeparator> {
    separators
        .iter()
        .copied()
        .filter(|separator| separator_hit_rect(separator).contains(pos))
        .min_by(|a, b| {
            let center_a = match a.orientation {
                Orientation::Horizontal => a.rect.center().x,
                Orientation::Vertical => a.rect.center().y,
            };
            let center_b = match b.orientation {
                Orientation::Horizontal => b.rect.center().x,
                Orientation::Vertical => b.rect.center().y,
            };
            let pos_axis = match a.orientation {
                Orientation::Horizontal => pos.x,
                Orientation::Vertical => pos.y,
            };
            (pos_axis - center_a)
                .abs()
                .total_cmp(&(pos_axis - center_b).abs())
        })
}

/// Ratio from the active separator drag at `pos`, clamped by the core layout
/// minimums.
pub(super) fn drag_ratio(core: &CoreState, drag: &SeparatorDrag, pos: egui::Pos2) -> Option<f32> {
    let position = match drag.orientation {
        Orientation::Horizontal => pos.x,
        Orientation::Vertical => pos.y,
    };
    core.layout_tree().separator_ratio_at(
        drag.first_view,
        drag.second_view,
        to_layout_rect(drag.area),
        position,
        VIEW_SEPARATOR_CSS,
    )
}

/// The view whose rect contains `pos`.
pub(super) fn view_at(rects: &[(ViewId, egui::Rect)], pos: egui::Pos2) -> Option<ViewId> {
    rects
        .iter()
        .find(|(_, rect)| rect.contains(pos))
        .map(|(view, _)| *view)
}

fn rect_for(rects: &[(ViewId, egui::Rect)], view: ViewId) -> Option<egui::Rect> {
    rects
        .iter()
        .find(|(id, _)| *id == view)
        .map(|(_, rect)| *rect)
}

fn pixel_size(rect: egui::Rect, pixels_per_point: f32, max_side: u32) -> (u32, u32) {
    let width = (rect.width() * pixels_per_point).round().max(1.0) as u32;
    let height = (rect.height() * pixels_per_point).round().max(1.0) as u32;
    (width.clamp(1, max_side), height.clamp(1, max_side))
}

fn upload_or_mark(
    ctx: &egui::Context,
    surface: &mut ViewSurface,
    state: RenderState,
    width: u32,
    height: u32,
    gpu_blit: bool,
    name: String,
) -> bool {
    if surface.renderer.backend() == Backend::Wgpu && gpu_blit {
        // The callback samples the offscreen texture directly; never read
        // it back to CPU or upload it as an egui texture.
        surface.texture = None;
        surface.rendered = Some(state);
        if surface.renderer.needs_redraw() {
            ctx.request_repaint();
        }
        return true;
    }
    let Ok(rgba) = surface.renderer.rgba() else {
        surface.rendered = None;
        return false;
    };
    let expected = width as usize * height as usize * 4;
    if rgba.len() != expected {
        surface.rendered = None;
        return false;
    }
    let image = egui::ColorImage::from_rgba_premultiplied([width as usize, height as usize], &rgba);
    let options = egui::TextureOptions::LINEAR;
    match &mut surface.texture {
        Some(texture) if texture.size() == [width as usize, height as usize] => {
            texture.set(image, options);
        }
        _ => {
            surface.texture = Some(ctx.load_texture(name, image, options));
        }
    }
    surface.rendered = Some(state);
    if surface.renderer.needs_redraw() {
        ctx.request_repaint();
    }
    true
}

fn paint_surface(
    gpu_blit: &mut Option<crate::paint::ChartBlit>,
    ui: &egui::Ui,
    rect: egui::Rect,
    view: Option<ViewId>,
    surface: &ViewSurface,
) -> bool {
    if surface.renderer.backend() == Backend::Wgpu
        && let Some(blit) = gpu_blit.as_mut()
        && let Some(paint) = blit.paint(view, &surface.renderer)
    {
        ui.painter()
            .add(egui_wgpu::Callback::new_paint_callback(rect, paint));
        return true;
    }
    if let Some(texture) = &surface.texture {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        ui.painter()
            .image(texture.id(), rect, uv, egui::Color32::WHITE);
        return true;
    }
    false
}

impl VvvApp {
    pub(super) fn chart_panel(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::color(GRUVBOX_DARK.canvas)))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                self.core.set_layout_area_css(rect.width(), rect.height());
                self.sync_surfaces();
                let rects = view_rects(&self.core, rect);
                let chart_rects: Vec<(ViewId, egui::Rect)> = rects
                    .iter()
                    .copied()
                    .filter(|&(view, _)| self.core.view_kind_for(view) != Some(ViewKind::Table))
                    .collect();
                let separators = view_separators(&self.core, rect);
                self.update_chart(ui.ctx(), rect, &rects);

                for (view, view_rect) in &chart_rects {
                    let Some(surface) = self.surfaces.get(view) else {
                        continue;
                    };
                    if surface.rendered.is_none() {
                        continue;
                    }
                    paint_surface(&mut self.gpu_blit, ui, *view_rect, Some(*view), surface);
                }
                for (view, view_rect) in &rects {
                    if self.core.view_kind_for(*view) == Some(ViewKind::Table) {
                        self.table_view_cell(ui, *view, *view_rect);
                    }
                }
                for separator in &separators {
                    ui.painter().rect_filled(
                        separator.rect,
                        egui::CornerRadius::ZERO,
                        theme::color(GRUVBOX_DARK.separator),
                    );
                }
                if rects.is_empty()
                    && let Some(surface) = self.empty.as_ref()
                    && surface.rendered.is_some()
                {
                    paint_surface(&mut self.gpu_blit, ui, rect, None, surface);
                }

                if rects.is_empty() {
                    self.empty_hint(ui, rect);
                } else {
                    for (view, view_rect) in &chart_rects {
                        let has_data = self
                            .core
                            .view_data_for(*view)
                            .is_some_and(|data| data.point_count() > 0);
                        if !has_data {
                            self.view_empty_hint(ui, *view_rect, *view);
                        }
                    }
                }
                let badges = id_badges(&self.core, &rects, &self.surfaces, self.prompt.is_active());
                paint_id_badges(ui, &badges);
            });
    }

    fn empty_hint(&self, ui: &egui::Ui, rect: egui::Rect) {
        self.centered_hint(ui, rect, "No dataset loaded - press : to open a CSV");
    }

    fn view_empty_hint(&self, ui: &egui::Ui, rect: egui::Rect, view: ViewId) {
        let text = match self.core.view_kind_for(view).unwrap_or_default() {
            ViewKind::Empty => format!("Empty view {view} - use :series-add"),
            kind => format!("Empty {} view {view} - use :series-add", kind.as_str()),
        };
        self.centered_hint(ui, rect, &text);
    }

    fn centered_hint(&self, ui: &egui::Ui, rect: egui::Rect, text: &str) {
        let painter = ui.painter().with_clip_rect(rect);
        let color = theme::color(GRUVBOX_DARK.text_secondary);
        let mut job = egui::text::LayoutJob {
            halign: egui::Align::Center,
            wrap: egui::text::TextWrapping {
                max_width: rect.width().max(1.0),
                ..Default::default()
            },
            ..Default::default()
        };
        job.append(
            text,
            0.0,
            egui::text::TextFormat {
                font_id: theme::ui_font(),
                color,
                ..Default::default()
            },
        );
        let galley = painter.layout_job(job);
        let pos = rect.center() - galley.rect.center().to_vec2();
        painter.galley(pos, galley, color);
    }

    fn render_state(&self, width: u32, height: u32) -> RenderState {
        RenderState {
            width,
            height,
            generation: self.core.generation(),
            data_generation: self.core.data_generation(),
            presentation_revision: self.core.presentation_revision(),
            viewport_revision: self.core.viewport_revision(),
            annotations_generation: self.core.annotations_generation(),
        }
    }

    /// Synchronizes the desired core viewport, forwards input, renders dirty
    /// views and keeps synchronized peer viewports aligned in the same frame.
    fn update_chart(
        &mut self,
        ctx: &egui::Context,
        rect: egui::Rect,
        rects: &[(ViewId, egui::Rect)],
    ) {
        let max_side = ctx.input(|input| input.max_texture_side).max(1) as u32;
        let pixels_per_point = ctx.pixels_per_point();
        let now_ms = ctx.input(|input| input.time * 1000.0);
        let full_rects = rects;
        let chart_rects: Vec<(ViewId, egui::Rect)> = full_rects
            .iter()
            .copied()
            .filter(|&(view, _)| self.core.view_kind_for(view) != Some(ViewKind::Table))
            .collect();

        if chart_rects.is_empty() {
            self.capture = None;
            if full_rects.is_empty() {
                let (width, height) = pixel_size(rect, pixels_per_point, max_side);
                let state = self.render_state(width, height);
                if let Some(surface) = self.empty.as_mut() {
                    let dirty = surface.rendered != Some(state) || surface.renderer.needs_redraw();
                    if dirty {
                        if surface.renderer.render_empty(width, height).is_ok() {
                            let _ = upload_or_mark(
                                ctx,
                                surface,
                                state,
                                width,
                                height,
                                self.gpu_blit.is_some(),
                                "vvv-chart-empty".to_owned(),
                            );
                        } else {
                            surface.rendered = None;
                        }
                    }
                }
            } else {
                let _ = self.collect_view_events(ctx, full_rects, pixels_per_point);
                self.apply_view_cursor(ctx, full_rects);
            }
            return;
        }
        let rects = chart_rects.as_slice();
        let mut events = self.collect_view_events(ctx, full_rects, pixels_per_point);

        let mut states: BTreeMap<ViewId, RenderState> = BTreeMap::new();
        let mut dirty: BTreeMap<ViewId, bool> = BTreeMap::new();
        let mut has_data: BTreeMap<ViewId, bool> = BTreeMap::new();
        for (view, view_rect) in rects {
            let (width, height) = pixel_size(*view_rect, pixels_per_point, max_side);
            let state = self.render_state(width, height);
            states.insert(*view, state);
            let data = self
                .core
                .view_data_for(*view)
                .is_some_and(|data| data.point_count() > 0);
            has_data.insert(*view, data);
            let has_events = events.get(view).is_some_and(|list| !list.is_empty());
            let is_dirty = self.surfaces.get(view).is_some_and(|surface| {
                surface.rendered != Some(state) || has_events || surface.renderer.needs_redraw()
            });
            if is_dirty {
                dirty.insert(*view, true);
            }
        }
        if dirty.is_empty() {
            self.apply_view_cursor(ctx, full_rects);
            return;
        }

        let data_generation = self.core.data_generation();
        let presentation_revision = self.core.presentation_revision();
        let viewport_revision = self.core.viewport_revision();
        let annotations_generation = self.core.annotations_generation();

        let mut ok: BTreeMap<ViewId, bool> = BTreeMap::new();
        for (view, _) in rects {
            if !dirty.contains_key(view) {
                continue;
            }
            if !has_data.get(view).copied().unwrap_or(false) {
                ok.insert(*view, true);
                continue;
            }
            let (width, height) = states
                .get(view)
                .map_or((1, 1), |state| (state.width, state.height));
            let Some(surface) = self.surfaces.get_mut(view) else {
                continue;
            };
            let Some(data) = self.core.view_data_for(*view) else {
                surface.rendered = None;
                ok.insert(*view, false);
                continue;
            };
            let style = self.core.view_chart_style_for(*view);
            let pane_styles: Vec<_> = self
                .core
                .view_pane_styles_for(*view)
                .iter()
                .map(|(&pane, &style)| (pane, style))
                .collect();
            let kind = self.core.view_kind_for(*view).unwrap_or_else(|| {
                if data.has_bars() {
                    ViewKind::Chart
                } else {
                    ViewKind::Plot
                }
            });
            let prepared = if kind == ViewKind::Chart && data.has_bars() {
                surface.renderer.prepare_chart_with_panes(
                    data,
                    data_generation,
                    presentation_revision,
                    style,
                    &pane_styles,
                    width,
                    height,
                    pixels_per_point,
                )
            } else {
                surface.renderer.prepare_plot(
                    data,
                    data_generation,
                    presentation_revision,
                    style,
                    width,
                    height,
                )
            };
            if prepared.is_err() {
                surface.rendered = None;
                ok.insert(*view, false);
            } else {
                ok.insert(*view, true);
            }
        }

        for (view, _) in rects {
            if !dirty.contains_key(view)
                || !has_data.get(view).copied().unwrap_or(false)
                || ok.get(view) != Some(&true)
            {
                continue;
            }
            let view_state = self.core.view_view_state_for(*view);
            let pane_views: Vec<_> = self
                .core
                .view_panes(*view)
                .into_iter()
                .map(|pane| (pane, self.core.view_pane_view_state_for(*view, pane)))
                .collect();
            let annotations = self.core.view_annotations_for(*view);
            let cursor = self.core.view_cursor_settings_for(*view);
            let applied = if let Some(surface) = self.surfaces.get_mut(view) {
                surface.renderer.set_cursor_settings(cursor);
                surface
                    .renderer
                    .apply_core_view_state(view_state, viewport_revision)
                    .is_ok()
                    && surface
                        .renderer
                        .apply_core_pane_view_state(&pane_views, viewport_revision)
                        .is_ok()
                    && surface
                        .renderer
                        .apply_annotations(annotations, annotations_generation, data_generation)
                        .is_ok()
            } else {
                false
            };
            if !applied {
                if let Some(surface) = self.surfaces.get_mut(view) {
                    surface.rendered = None;
                }
                ok.insert(*view, false);
            }
        }

        let mut live_states = Vec::new();
        let mut live_panes = Vec::new();
        let mut pane_clicks: Vec<(ViewId, PaneId)> = Vec::new();
        for (view, _) in rects {
            let Some(view_events) = events.remove(view) else {
                continue;
            };
            if view_events.is_empty()
                || !has_data.get(view).copied().unwrap_or(false)
                || ok.get(view) != Some(&true)
            {
                continue;
            }
            let Some(surface) = self.surfaces.get_mut(view) else {
                continue;
            };
            for event in view_events {
                if let InputEvent::PointerDown {
                    pos,
                    button: Button::Left,
                    ..
                } = &event
                    && let Some(pane) = surface.renderer.chart_pane_at(*pos)
                {
                    pane_clicks.push((*view, pane));
                }
                let is_pointer = matches!(
                    &event,
                    InputEvent::PointerMove { .. }
                        | InputEvent::PointerDown { .. }
                        | InputEvent::PointerUp { .. }
                        | InputEvent::PointerCancel { .. }
                        | InputEvent::PointerLeave
                        | InputEvent::DoubleClick { .. }
                );
                let result = surface.renderer.handle_input(event);
                if is_pointer {
                    surface.cursor = result.cursor;
                }
            }
            if let Some(live) = surface.renderer.take_engine_view_state() {
                live_states.push((*view, live));
            }
            for (pane, state) in surface.renderer.take_engine_pane_view_states() {
                live_panes.push((*view, pane, state));
            }
        }

        for (view, pane, state) in live_panes {
            self.core
                .record_engine_pane_view_state_for(view, pane, state);
            ctx.request_repaint();
        }
        for (view, pane) in pane_clicks {
            if self.core.set_view_active_pane(view, Some(pane)).is_ok() {
                ctx.request_repaint();
            }
        }
        let revision_before = self.core.viewport_revision();
        for (view, live) in live_states {
            self.core.record_engine_view_state_for(view, live);
            ctx.request_repaint();
        }
        if self.core.viewport_revision() != revision_before {
            let revision = self.core.viewport_revision();
            for (view, _) in rects {
                if !has_data.get(view).copied().unwrap_or(false) || ok.get(view) == Some(&false) {
                    continue;
                }
                let view_state = self.core.view_view_state_for(*view);
                let pane_views: Vec<_> = self
                    .core
                    .view_panes(*view)
                    .into_iter()
                    .map(|pane| (pane, self.core.view_pane_view_state_for(*view, pane)))
                    .collect();
                let applied = if let Some(surface) = self.surfaces.get_mut(view) {
                    surface
                        .renderer
                        .apply_core_view_state(view_state, revision)
                        .is_ok()
                        && surface
                            .renderer
                            .apply_core_pane_view_state(&pane_views, revision)
                            .is_ok()
                } else {
                    false
                };
                if applied {
                    dirty.insert(*view, true);
                    ok.insert(*view, true);
                } else {
                    if let Some(surface) = self.surfaces.get_mut(view) {
                        surface.rendered = None;
                    }
                    ok.insert(*view, false);
                }
            }
        }

        let mut post_live = Vec::new();
        let mut post_live_panes = Vec::new();
        for (view, _) in rects {
            if !dirty.contains_key(view) {
                continue;
            }
            let (width, height) = states
                .get(view)
                .map_or((1, 1), |state| (state.width, state.height));
            let state = self.render_state(width, height);
            if !has_data.get(view).copied().unwrap_or(false) {
                if self.capture == Some(*view) {
                    self.capture = None;
                }
                if let Some(surface) = self.surfaces.get_mut(view) {
                    surface.pointer_inside = false;
                    surface.cursor = CursorIcon::Default;
                    if surface.renderer.render_empty(width, height).is_ok() {
                        let name = format!("vvv-chart-{}", view.get());
                        let _ = upload_or_mark(
                            ctx,
                            surface,
                            state,
                            width,
                            height,
                            self.gpu_blit.is_some(),
                            name,
                        );
                    } else {
                        surface.rendered = None;
                    }
                }
                continue;
            }
            if ok.get(view) != Some(&true) {
                continue;
            }
            let Some(surface) = self.surfaces.get_mut(view) else {
                continue;
            };
            if surface.renderer.render_frame(now_ms).is_err() {
                surface.rendered = None;
                continue;
            }
            if let Some(area) = surface.renderer.pane_area_height_css() {
                self.core.set_view_pane_area_height_css(*view, area);
            }
            if let Some(height) = surface.renderer.primary_pane_height_css() {
                self.core
                    .set_view_primary_pane_area_height_css(*view, height);
            }
            let name = format!("vvv-chart-{}", view.get());
            let _ = upload_or_mark(
                ctx,
                surface,
                state,
                width,
                height,
                self.gpu_blit.is_some(),
                name,
            );
            if let Some(live) = surface.renderer.take_engine_view_state() {
                post_live.push((*view, live));
            }
            for (pane, state) in surface.renderer.take_engine_pane_view_states() {
                post_live_panes.push((*view, pane, state));
            }
        }

        for (view, pane, state) in post_live_panes {
            self.core
                .record_engine_pane_view_state_for(view, pane, state);
            ctx.request_repaint();
        }
        let revision_before = self.core.viewport_revision();
        for (view, live) in post_live {
            self.core.record_engine_view_state_for(view, live);
            ctx.request_repaint();
        }
        if self.core.viewport_revision() != revision_before {
            ctx.request_repaint();
        }
        self.apply_view_cursor(ctx, full_rects);
    }

    fn apply_view_cursor(&self, ctx: &egui::Context, rects: &[(ViewId, egui::Rect)]) {
        if self.prompt.is_active() {
            return;
        }
        let hover = ctx.input(|input| input.pointer.hover_pos());
        if let Some(drag) = self.separator_drag {
            ctx.set_cursor_icon(match drag.orientation {
                Orientation::Horizontal => egui::CursorIcon::ResizeHorizontal,
                Orientation::Vertical => egui::CursorIcon::ResizeVertical,
            });
            return;
        }
        let separators = rects_area(rects)
            .map(|area| view_separators(&self.core, area))
            .unwrap_or_default();
        if self.capture.is_none()
            && let Some(pos) = hover
            && let Some(separator) = separator_at(&separators, pos)
        {
            ctx.set_cursor_icon(match separator.orientation {
                Orientation::Horizontal => egui::CursorIcon::ResizeHorizontal,
                Orientation::Vertical => egui::CursorIcon::ResizeVertical,
            });
            return;
        }
        let target = self
            .capture
            .or_else(|| hover.and_then(|pos| view_at(rects, pos)));
        let Some(view) = target else {
            return;
        };
        let Some(surface) = self.surfaces.get(&view) else {
            return;
        };
        let over =
            hover.is_some_and(|pos| rect_for(rects, view).is_some_and(|rect| rect.contains(pos)));
        if self.capture == Some(view) || surface.pointer_inside || over {
            apply_cursor(ctx, surface.cursor);
        }
    }
}
