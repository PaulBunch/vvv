// SPDX-FileCopyrightText: FerroChart contributors
// SPDX-FileCopyrightText: 2026 Paul Bunch (modifications)
// SPDX-License-Identifier: Apache-2.0
//
// Modified from FerroChart 0.6.0.
// Hit testing follows drawn stacked/base geometry and supports magnet snapping.
// Point proximity and magnet snapping share a radius; sorted lines/areas hit only within it.
// See the top-level NOTICE and REUSE.toml for full upstream attribution.

//! Hit testing: the element under the pointer, in the geometry of the last
//! layout. No allocation.
//!
//! - Lines and scatter: the nearest point within the cursor radius (plus
//!   vertex or symbol size); a sorted x scans a bounded window around the
//!   pointer, otherwise the grid index is queried.
//! - Areas: the drawn band under the pointer within the cursor radius;
//!   stacked layers select the layer under the pointer.
//! - Bars, waterfalls and cells: the rectangle under the pointer.
//! - Magnet snapping searches the nearest visible drawn element or layer
//!   within the cursor radius.
//!
//! Marks drawn later win ties.

use ferrochart_core::geom::{Css, PointPx, RectPx};

use crate::axis::{Axis, AxisKind};
use crate::draw::{Geometry, clamp_px, visible_range};
use crate::interact::Hit;
use crate::mark::{MarkEntry, MarkKind, WaterfallStep};
use crate::shapes::{Bar, BarGeom, CellGeom, WaterfallGeom, area_span, edge_px, waterfall_items};

/// Points with a non-finite y are skipped when scanning near the nearest x,
/// up to this many on each side.
const MAX_GAP_SCAN: usize = 64;
/// Scatter diameter without a size column or `point_size` (as drawn).
const DEFAULT_POINT_CSS: f32 = 6.0;

/// What the overlay highlights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Shape {
    /// A point drawn with diameter `size` (0: a line vertex without symbol).
    Point { pos: PointPx, size: f32 },
    /// A bar or a cell; `anchor` is the drawn anchor of crosshairs and
    /// tooltips.
    Rect { rect: RectPx, anchor: PointPx },
}

impl Shape {
    /// The anchor of crosshairs and tooltips.
    pub fn anchor(self) -> PointPx {
        match self {
            Self::Point { pos, .. } => pos,
            Self::Rect { anchor, .. } => anchor,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Hover,
    Magnet,
}

/// The best candidate so far: smaller distances win, then earlier finds
/// (marks are visited topmost first).
struct Best {
    dist: f32,
    found: Option<(usize, usize, Shape, f64)>,
}

impl Best {
    fn offer(&mut self, dist: f32, mark: usize, index: usize, shape: Shape, y: f64) {
        if dist < self.dist {
            self.dist = dist;
            self.found = Some((mark, index, shape, y));
        }
    }
}

/// The data values a point would need to be drawn within `r` px of pixel
/// position `p` on `a` (points sit at slot centers on category axes).
fn data_range(a: &Axis, p: f32, r: f32) -> (f64, f64) {
    let (u, v) = (a.value_at(f64::from(p - r)), a.value_at(f64::from(p + r)));
    let off = if a.opts.kind == AxisKind::Category {
        0.5
    } else {
        0.0
    };
    (u.min(v) - off, u.max(v) - off)
}

/// The raw data-coordinate range visible between two pixels on `a`.
fn axis_range(a: &Axis, p0: f32, p1: f32) -> (f64, f64) {
    let u = a.value_at(f64::from(p0));
    let v = a.value_at(f64::from(p1));
    (u.min(v), u.max(v))
}

/// The visible data range of raw point values on `a` (category points sit at
/// slot centers).
fn point_range(a: &Axis, p0: f32, p1: f32) -> (f64, f64) {
    let (a0, _) = data_range(a, p0, 0.0);
    let (a1, _) = data_range(a, p1, 0.0);
    (a0.min(a1), a0.max(a1))
}

fn point_of(x: &Axis, ya: &Axis, m: &MarkEntry, i: usize) -> PointPx {
    PointPx {
        x: clamp_px(x.point_px(m.data.x[i])),
        y: clamp_px(ya.point_px(m.data.y[i])),
    }
}

fn dist(a: PointPx, b: PointPx) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Distance from `p` to `r` (0 inside).
fn rect_dist(p: PointPx, r: RectPx) -> f32 {
    let dx = if p.x < r.x {
        r.x - p.x
    } else if p.x > r.right() {
        p.x - r.right()
    } else {
        0.0
    };
    let dy = if p.y < r.y {
        r.y - p.y
    } else if p.y > r.bottom() {
        p.y - r.bottom()
    } else {
        0.0
    };
    dx.hypot(dy)
}

fn center(r: RectPx) -> PointPx {
    PointPx {
        x: r.x + r.w * 0.5,
        y: r.y + r.h * 0.5,
    }
}

fn rect_shape(rect: RectPx) -> Shape {
    Shape::Rect {
        rect,
        anchor: center(rect),
    }
}

/// Where a bar's drawn anchor is: the slot center and the pixel of the `to`
/// (upper drawn) edge along the value axis.
fn bar_anchor(m: &MarkEntry, b: &Bar) -> PointPx {
    if m.horizontal() {
        PointPx {
            x: b.px.1,
            y: b.rect.y + b.rect.h * 0.5,
        }
    } else {
        PointPx {
            x: b.rect.x + b.rect.w * 0.5,
            y: b.px.1,
        }
    }
}

/// The element under `p`, its shape and the y it reports.
pub(crate) fn hit_at(c: &Geometry<'_>, marks: &[MarkEntry], p: PointPx) -> Option<(Hit, Shape)> {
    if !c.plot.contains(p) {
        return None;
    }
    search(c, marks, p, Mode::Hover)
}

/// The nearest visible drawn element or layer to `p` (magnet), without a
/// hover tolerance.
pub(crate) fn snap_at(c: &Geometry<'_>, marks: &[MarkEntry], p: PointPx) -> Option<(Hit, Shape)> {
    if !c.plot.contains(p) {
        return None;
    }
    search(c, marks, p, Mode::Magnet)
}

fn search(c: &Geometry<'_>, marks: &[MarkEntry], p: PointPx, mode: Mode) -> Option<(Hit, Shape)> {
    let mut best = Best {
        dist: f32::INFINITY,
        found: None,
    };
    for (k, m) in marks.iter().enumerate().rev() {
        if !(m.opts.visible && m.opts.hoverable) || m.data.is_empty() {
            continue;
        }
        match m.kind {
            MarkKind::Line => line(c, m, k, p, &mut best, mode),
            MarkKind::Area => area(c, marks, m, k, p, &mut best, mode),
            MarkKind::Scatter => scatter(c, m, k, p, &mut best, mode),
            MarkKind::Bars => bars(c, marks, m, k, p, &mut best, mode),
            MarkKind::Waterfall => waterfall(c, m, k, p, &mut best, mode),
            MarkKind::Cells => cells(c, m, k, p, &mut best, mode),
        }
        if best.dist <= 0.0 {
            break;
        }
    }
    let (k, i, shape, y) = best.found?;
    let m = &marks[k];
    let pos = shape.anchor();
    Some((
        Hit {
            mark: m.id,
            index: i,
            x: m.data.x[i],
            y,
            pos: ferrochart_core::geom::PointCss {
                x: pos.x / c.dpr,
                y: pos.y / c.dpr,
            },
        },
        shape,
    ))
}

fn line(c: &Geometry<'_>, m: &MarkEntry, k: usize, p: PointPx, best: &mut Best, mode: Mode) {
    let d = &m.data;
    let ya = c.axis(m.opts.y_axis);
    let vertex = c.px(Css(m.opts.point_size.0.max(0.0)));
    let radius = c.cursor_radius_px();
    let ok = |i: usize| {
        let q = point_of(c.x, ya, m, i);
        (q.x.is_finite() && q.y.is_finite()).then_some(q)
    };
    let mut consider = |i: usize, q: PointPx| {
        best.offer(
            dist(p, q),
            k,
            i,
            Shape::Point {
                pos: q,
                size: vertex,
            },
            d.y[i],
        );
    };
    if m.x_sorted {
        if mode == Mode::Magnet {
            let (i0, i1) = visible_range(&d.x, true, c.x.view);
            if i0 >= i1 {
                return;
            }
            let (v, _) = data_range(c.x, p.x, 0.0);
            let j = i0 + d.x[i0..i1].partition_point(|&w| w < v);
            let mut near = |i: usize| {
                if let Some(q) = ok(i)
                    && c.plot.contains(q)
                    && dist(p, q) <= radius
                {
                    consider(i, q);
                }
            };
            (j..i1).take(MAX_GAP_SCAN).for_each(&mut near);
            (i0..j).rev().take(MAX_GAP_SCAN).for_each(&mut near);
            return;
        }
        let reach = radius + vertex * 0.5;
        let (v, _) = data_range(c.x, p.x, 0.0);
        let j = d.x.partition_point(|&w| w < v);
        let mut near = |i: usize| {
            if let Some(q) = ok(i)
                && dist(p, q) <= reach
            {
                consider(i, q);
            }
        };
        (j..d.len()).take(MAX_GAP_SCAN).for_each(&mut near);
        (0..j).rev().take(MAX_GAP_SCAN).for_each(&mut near);
        return;
    }
    if mode == Mode::Magnet {
        let mut near = |i: usize| {
            if let Some(q) = ok(i)
                && c.plot.contains(q)
                && dist(p, q) <= radius
            {
                consider(i, q);
            }
        };
        match &m.grid {
            Some(g) => {
                g.query(
                    data_range(c.x, p.x, radius),
                    data_range(ya, p.y, radius),
                    &mut near,
                );
                near(d.len() - 1);
            }
            None => (0..d.len()).for_each(near),
        }
        return;
    }
    let reach = radius + vertex * 0.5;
    let mut near = |i: usize| {
        if let Some(q) = ok(i)
            && dist(p, q) <= reach
        {
            consider(i, q);
        }
    };
    match &m.grid {
        Some(g) => {
            g.query(
                data_range(c.x, p.x, reach),
                data_range(ya, p.y, reach),
                &mut near,
            );
            near(d.len() - 1);
        }
        None => (0..d.len()).for_each(near),
    }
}

/// One drawn area point: its x anchor, upper drawn edge and pixel band.
struct AreaPoint {
    x: f32,
    anchor: PointPx,
    hi: f64,
    band: (f32, f32),
}

fn area_point(
    c: &Geometry<'_>,
    all: &[MarkEntry],
    m: &MarkEntry,
    i: usize,
    ya: &Axis,
) -> Option<AreaPoint> {
    let v = *m.data.y.get(i)?;
    let xv = *m.data.x.get(i)?;
    if !(v.is_finite() && xv.is_finite()) {
        return None;
    }
    let x = clamp_px(c.x.point_px(xv));
    if !x.is_finite() {
        return None;
    }
    let (lo, hi) = area_span(all, m, i);
    if !(lo.is_finite() && hi.is_finite()) {
        return None;
    }
    let p_lo = edge_px(ya, lo);
    let p_hi = edge_px(ya, hi);
    if !(p_lo.is_finite() && p_hi.is_finite()) {
        return None;
    }
    Some(AreaPoint {
        x,
        anchor: PointPx { x, y: p_hi },
        hi,
        band: (p_lo.min(p_hi), p_lo.max(p_hi)),
    })
}

fn band_dist(p: PointPx, ap: &AreaPoint) -> f32 {
    let dx = (p.x - ap.x).abs();
    let dy = if p.y < ap.band.0 {
        ap.band.0 - p.y
    } else if p.y > ap.band.1 {
        p.y - ap.band.1
    } else {
        0.0
    };
    dx.hypot(dy)
}

fn in_band(p: PointPx, ap: &AreaPoint) -> bool {
    p.y >= ap.band.0 && p.y <= ap.band.1
}

fn area_visible(c: &Geometry<'_>, ap: &AreaPoint) -> bool {
    ap.x >= c.plot.x
        && ap.x <= c.plot.right()
        && ap.band.0 <= c.plot.bottom()
        && ap.band.1 >= c.plot.y
}

fn area(
    c: &Geometry<'_>,
    all: &[MarkEntry],
    m: &MarkEntry,
    k: usize,
    p: PointPx,
    best: &mut Best,
    mode: Mode,
) {
    let d = &m.data;
    let ya = c.axis(m.opts.y_axis);
    let vertex = c.px(Css(m.opts.point_size.0.max(0.0)));
    let radius = c.cursor_radius_px();
    let mut consider = |i: usize, ap: AreaPoint, distance: f32| {
        best.offer(
            distance,
            k,
            i,
            Shape::Point {
                pos: ap.anchor,
                size: vertex,
            },
            ap.hi,
        );
    };
    if m.x_sorted {
        if mode == Mode::Magnet {
            let (i0, i1) = visible_range(&d.x, true, c.x.view);
            if i0 >= i1 {
                return;
            }
            let (v, _) = data_range(c.x, p.x, 0.0);
            let j = i0 + d.x[i0..i1].partition_point(|&w| w < v);
            let mut near = |i: usize| {
                if let Some(ap) = area_point(c, all, m, i, ya)
                    && area_visible(c, &ap)
                {
                    let distance = band_dist(p, &ap);
                    if distance <= radius {
                        consider(i, ap, distance);
                    }
                }
            };
            (j..i1).take(MAX_GAP_SCAN).for_each(&mut near);
            (i0..j).rev().take(MAX_GAP_SCAN).for_each(&mut near);
            return;
        }
        let (v, _) = data_range(c.x, p.x, 0.0);
        let j = d.x.partition_point(|&w| w < v);
        let mut near = |i: usize| {
            if let Some(ap) = area_point(c, all, m, i, ya)
                && (ap.x - p.x).abs() <= radius
                && in_band(p, &ap)
            {
                let distance = band_dist(p, &ap);
                consider(i, ap, distance);
            }
        };
        (j..d.len()).take(MAX_GAP_SCAN).for_each(&mut near);
        (0..j).rev().take(MAX_GAP_SCAN).for_each(&mut near);
        return;
    }
    if mode == Mode::Magnet {
        let mut near = |i: usize| {
            if let Some(ap) = area_point(c, all, m, i, ya)
                && area_visible(c, &ap)
            {
                let distance = band_dist(p, &ap);
                if distance <= radius {
                    consider(i, ap, distance);
                }
            }
        };
        match &m.grid {
            Some(g) => {
                g.query(
                    data_range(c.x, p.x, radius),
                    (f64::MIN, f64::MAX),
                    &mut near,
                );
                near(d.len() - 1);
            }
            None => (0..d.len()).for_each(near),
        }
        return;
    }
    let mut near = |i: usize| {
        if let Some(ap) = area_point(c, all, m, i, ya)
            && (ap.x - p.x).abs() <= radius
            && in_band(p, &ap)
        {
            let distance = band_dist(p, &ap);
            consider(i, ap, distance);
        }
    };
    match &m.grid {
        Some(g) => {
            g.query(
                data_range(c.x, p.x, radius),
                (f64::MIN, f64::MAX),
                &mut near,
            );
            near(d.len() - 1);
        }
        None => (0..d.len()).for_each(near),
    }
}

fn scatter(c: &Geometry<'_>, m: &MarkEntry, k: usize, p: PointPx, best: &mut Best, mode: Mode) {
    let d = &m.data;
    let ya = c.axis(m.opts.y_axis);
    let default_css = if m.opts.point_size.0 > 0.0 {
        m.opts.point_size.0
    } else {
        DEFAULT_POINT_CSS
    };
    let size = |i: usize| {
        let s = d
            .size
            .as_ref()
            .and_then(|s| s.get(i))
            .copied()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(default_css);
        c.px(Css(s))
    };
    let radius = c.cursor_radius_px();
    if mode == Mode::Magnet {
        let mut near = |i: usize| {
            let q = point_of(c.x, ya, m, i);
            if q.x.is_finite() && q.y.is_finite() && c.plot.contains(q) {
                let e = dist(p, q);
                if e <= radius {
                    let s = size(i);
                    best.offer(e, k, i, Shape::Point { pos: q, size: s }, d.y[i]);
                }
            }
        };
        match &m.grid {
            Some(g) => {
                g.query(
                    point_range(c.x, c.plot.x, c.plot.right()),
                    point_range(ya, c.plot.y, c.plot.bottom()),
                    &mut near,
                );
                near(d.len() - 1);
            }
            None => (0..d.len()).for_each(near),
        }
        return;
    }
    let mut near = |i: usize| {
        let q = point_of(c.x, ya, m, i);
        let s = size(i);
        let e = dist(p, q);
        if e.is_finite() && e <= s * 0.5 + radius {
            best.offer(e, k, i, Shape::Point { pos: q, size: s }, d.y[i]);
        }
    };
    match &m.grid {
        Some(g) => {
            // The largest symbol bounds the search box.
            let r = c.px(Css(m.max_size.max(default_css))) * 0.5 + radius;
            g.query(data_range(c.x, p.x, r), data_range(ya, p.y, r), &mut near);
            near(d.len() - 1);
        }
        None => (0..d.len()).for_each(near),
    }
}

fn bars(
    c: &Geometry<'_>,
    all: &[MarkEntry],
    m: &MarkEntry,
    k: usize,
    p: PointPx,
    best: &mut Best,
    mode: Mode,
) {
    let ya = c.axis(m.opts.y_axis);
    let g = BarGeom::new(c.x, ya, c.plot, all, m);
    let hz = m.horizontal();
    let radius = c.cursor_radius_px();
    if mode == Mode::Hover {
        let mut check = |i: usize| {
            if let Some(b) = g.bar(i)
                && b.rect.contains(p)
            {
                best.offer(
                    0.0,
                    k,
                    i,
                    Shape::Rect {
                        rect: b.rect,
                        anchor: bar_anchor(m, &b),
                    },
                    b.to,
                );
            }
        };
        if !hz && m.x_sorted {
            let (half, off) = g.reach();
            let v = c.x.value_at(f64::from(p.x));
            let (i0, i1) = visible_range(g.cats(), true, (v - off - half, v - off + half));
            (i0..i1).for_each(&mut check);
        } else {
            (0..m.data.len()).for_each(&mut check);
        }
        return;
    }
    if !hz && m.x_sorted {
        let cats = g.cats();
        let (i0, i1) = visible_range(cats, true, g.ca.view);
        if i0 >= i1 {
            return;
        }
        let (_half, off) = g.reach();
        let target = g.ca.value_at(f64::from(p.x)) - off;
        let j = i0 + cats[i0..i1].partition_point(|&w| w < target);
        for i in j..i1 {
            let Some((lo, hi)) = g.cat_px(i) else {
                break;
            };
            let dx = if p.x < lo {
                lo - p.x
            } else if p.x > hi {
                p.x - hi
            } else {
                0.0
            };
            if dx > best.dist.min(radius) {
                break;
            }
            if let Some(b) = g.bar(i) {
                let distance = rect_dist(p, b.rect);
                if distance <= radius {
                    best.offer(
                        distance,
                        k,
                        i,
                        Shape::Rect {
                            rect: b.rect,
                            anchor: bar_anchor(m, &b),
                        },
                        b.to,
                    );
                }
            }
        }
        for i in (i0..j).rev() {
            let Some((lo, hi)) = g.cat_px(i) else {
                break;
            };
            let dx = if p.x < lo {
                lo - p.x
            } else if p.x > hi {
                p.x - hi
            } else {
                0.0
            };
            if dx > best.dist.min(radius) {
                break;
            }
            if let Some(b) = g.bar(i) {
                let distance = rect_dist(p, b.rect);
                if distance <= radius {
                    best.offer(
                        distance,
                        k,
                        i,
                        Shape::Rect {
                            rect: b.rect,
                            anchor: bar_anchor(m, &b),
                        },
                        b.to,
                    );
                }
            }
        }
        return;
    }
    for i in 0..m.data.len() {
        if let Some(b) = g.bar(i) {
            let distance = rect_dist(p, b.rect);
            if distance <= radius {
                best.offer(
                    distance,
                    k,
                    i,
                    Shape::Rect {
                        rect: b.rect,
                        anchor: bar_anchor(m, &b),
                    },
                    b.to,
                );
            }
        }
    }
}

fn waterfall(c: &Geometry<'_>, m: &MarkEntry, k: usize, p: PointPx, best: &mut Best, mode: Mode) {
    let g = WaterfallGeom::new(c.x, c.axis(m.opts.y_axis), m);
    let hz = m.horizontal();
    let radius = c.cursor_radius_px();
    waterfall_items(c.theme, m, |i, from, to, shown, _, _| {
        let rect = g.rect(hz, i, from, to);
        let delta = m
            .data
            .step
            .as_ref()
            .and_then(|s| s.get(i))
            .copied()
            .unwrap_or_default()
            == WaterfallStep::Delta;
        let y = if delta { shown } else { to };
        match mode {
            Mode::Hover => {
                if rect.contains(p) {
                    best.offer(0.0, k, i, rect_shape(rect), y);
                }
            }
            Mode::Magnet => {
                let visible = rect.x < c.plot.right()
                    && c.plot.x < rect.right()
                    && rect.y < c.plot.bottom()
                    && c.plot.y < rect.bottom();
                let distance = rect_dist(p, rect);
                if visible && distance <= radius {
                    best.offer(distance, k, i, rect_shape(rect), y);
                }
            }
        }
    });
}

fn cells(c: &Geometry<'_>, m: &MarkEntry, k: usize, p: PointPx, best: &mut Best, mode: Mode) {
    let d = &m.data;
    let ya = c.axis(m.opts.y_axis);
    let g = CellGeom::new(c.x, ya, c.plot, m);
    let radius = c.cursor_radius_px();
    let near = |i: usize, best: &mut Best| {
        if let Some(r) = g.rect(i)
            && r.contains(p)
        {
            best.offer(0.0, k, i, rect_shape(r), d.y[i]);
        }
    };
    match &m.grid {
        Some(grid) => {
            let vx = c.x.value_at(f64::from(p.x)) - g.ox;
            let vy = ya.value_at(f64::from(p.y)) - g.oy;
            grid.query((vx - g.hx, vx + g.hx), (vy - g.hy, vy + g.hy), |i| {
                near(i, best);
            });
            near(d.len() - 1, best);
        }
        None => (0..d.len()).for_each(|i| near(i, best)),
    }
    if mode == Mode::Hover || best.dist <= 0.0 {
        return;
    }
    let check = |i: usize, best: &mut Best| {
        if let Some(r) = g.rect(i) {
            let distance = rect_dist(p, r);
            if distance <= radius {
                best.offer(distance, k, i, rect_shape(r), d.y[i]);
            }
        }
    };
    match &m.grid {
        Some(grid) => {
            let xs = axis_range(c.x, c.plot.x, c.plot.right());
            let ys = axis_range(ya, c.plot.y, c.plot.bottom());
            let x0 = xs.0 - g.ox - g.hx;
            let x1 = xs.1 - g.ox + g.hx;
            let y0 = ys.0 - g.oy - g.hy;
            let y1 = ys.1 - g.oy + g.hy;
            grid.query((x0, x1), (y0, y1), |i| check(i, best));
            check(d.len() - 1, best);
        }
        None => (0..d.len()).for_each(|i| check(i, best)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axis::{AxisId, AxisOptions, AxisRange};
    use crate::mark::{MarkData, MarkKind, MarkOptions};
    use crate::plot::{Plot, PlotOptions};
    use ferrochart_core::geom::{PointCss, SizeCss};
    use ferrochart_core::testing::MonoMeasurer;

    fn plot(x: AxisOptions) -> Plot {
        let mut p = Plot::new(PlotOptions::default());
        p.resize(SizeCss { w: 400.0, h: 300.0 }, 1.0);
        p.set_axis(AxisId::X, x).expect("x axis");
        p.set_axis(
            AxisId::Right,
            AxisOptions {
                range: AxisRange::Fixed(0.0, 10.0),
                ..AxisOptions::linear()
            },
        )
        .expect("right axis");
        p
    }

    fn stacked_bars() -> (Plot, crate::mark::MarkId, crate::mark::MarkId) {
        let mut p = plot(AxisOptions::category());
        let opts = || MarkOptions {
            stack: Some(1),
            ..MarkOptions::default()
        };
        let a = p.add_mark(MarkKind::Bars, opts()).expect("bar a");
        p.set_data(a, MarkData::xy(vec![0.0], vec![2.0]))
            .expect("data a");
        let b = p.add_mark(MarkKind::Bars, opts()).expect("bar b");
        p.set_data(b, MarkData::xy(vec![0.0], vec![3.0]))
            .expect("data b");
        p.build_frame(0.0, &MonoMeasurer);
        (p, a, b)
    }

    #[test]
    fn stacked_bars_report_drawn_layer_upper_edge_and_anchor() {
        let (p, a, b) = stacked_bars();
        let plot = p.layout().plot;
        let cx = plot.x + plot.w * 0.5;
        let y_top = p.value_to_px(AxisId::Right, 4.0).expect("y px").0;
        let top = p
            .hit_test(PointCss { x: cx, y: y_top })
            .expect("top layer hit");
        assert_eq!(top.mark, b);
        assert!((top.y - 5.0).abs() < 1e-9, "drawn upper edge: {}", top.y);
        let edge = p.value_to_px(AxisId::Right, 5.0).expect("edge px").0;
        assert!((top.pos.y - edge).abs() < 1.0, "anchor {}", top.pos.y);
        assert!((top.pos.x - cx).abs() < 1.0, "anchor x {}", top.pos.x);

        let y_low = p.value_to_px(AxisId::Right, 1.0).expect("y px").0;
        let low = p
            .hit_test(PointCss { x: cx, y: y_low })
            .expect("lower layer hit");
        assert_eq!(low.mark, a);
        assert!((low.y - 2.0).abs() < 1e-9, "drawn upper edge: {}", low.y);
        let edge = p.value_to_px(AxisId::Right, 2.0).expect("edge px").0;
        assert!((low.pos.y - edge).abs() < 1.0, "anchor {}", low.pos.y);
    }

    #[test]
    fn magnet_snaps_to_nearest_bar_within_radius() {
        let (mut p, _a, b) = stacked_bars();
        let plot = p.layout().plot;
        let left = p.value_to_px(AxisId::X, 0.1).expect("bar left").0;
        let ppx = PointPx {
            x: left - 3.0,
            y: p.value_to_px(AxisId::Right, 4.0).expect("y px").0,
        };
        assert!(plot.contains(ppx));
        assert!(p.hit_shape(ppx).is_none(), "hover needs containment");
        let (hit, _) = p.snap_shape(ppx).expect("magnet snaps to nearest bar");
        assert_eq!(hit.mark, b);
        assert!((hit.y - 5.0).abs() < 1e-9, "drawn upper edge: {}", hit.y);
        p.set_cursor_radius(1.0);
        assert!(p.snap_shape(ppx).is_none(), "magnet respects the radius");
    }

    fn line_plot(xs: Vec<f64>, ys: Vec<f64>) -> Plot {
        let mut p = Plot::new(PlotOptions::default());
        p.resize(SizeCss { w: 400.0, h: 300.0 }, 1.0);
        p.set_axis(
            AxisId::X,
            AxisOptions {
                range: AxisRange::Fixed(0.0, 10.0),
                ..AxisOptions::linear()
            },
        )
        .expect("x axis");
        p.set_axis(
            AxisId::Right,
            AxisOptions {
                range: AxisRange::Fixed(0.0, 10.0),
                ..AxisOptions::linear()
            },
        )
        .expect("right axis");
        let m = p
            .add_mark(MarkKind::Line, MarkOptions::default())
            .expect("mark");
        p.set_data(m, MarkData::xy(xs, ys)).expect("data");
        p.build_frame(0.0, &MonoMeasurer);
        p
    }

    #[test]
    fn lines_hit_only_within_the_proximity_radius() {
        for (xs, ys) in [
            (vec![2.0, 8.0], vec![5.0, 5.0]),
            (vec![8.0, 2.0], vec![5.0, 5.0]),
        ] {
            let mut p = line_plot(xs.clone(), ys.clone());
            let x = p.value_to_px(AxisId::X, 2.0).expect("x px").0;
            let y = p.value_to_px(AxisId::Right, 5.0).expect("y px").0;
            assert!(
                p.hit_test(PointCss { x, y }).is_some(),
                "point hit for {xs:?}"
            );
            let far = PointCss { x, y: y - 30.0 };
            let far_px = PointPx { x: far.x, y: far.y };
            assert!(p.hit_test(far).is_none(), "far y must not hit for {xs:?}");
            assert!(
                p.snap_shape(far_px).is_none(),
                "magnet respects radius for {xs:?}"
            );
            p.set_cursor_radius(100.0);
            assert!(
                p.snap_shape(far_px).is_some(),
                "radius can widen snapping for {xs:?}"
            );
        }
    }

    #[test]
    fn stacked_areas_report_drawn_layer_upper_edge_and_anchor() {
        let mut p = plot(AxisOptions {
            range: AxisRange::Fixed(-0.5, 1.5),
            ..AxisOptions::linear()
        });
        let opts = || MarkOptions {
            stack: Some(1),
            ..MarkOptions::default()
        };
        let a = p.add_mark(MarkKind::Area, opts()).expect("area a");
        p.set_data(a, MarkData::xy(vec![0.0, 1.0], vec![2.0, 2.0]))
            .expect("data a");
        let b = p.add_mark(MarkKind::Area, opts()).expect("area b");
        p.set_data(b, MarkData::xy(vec![0.0, 1.0], vec![3.0, 3.0]))
            .expect("data b");
        p.build_frame(0.0, &MonoMeasurer);
        let x0 = p.value_to_px(AxisId::X, 0.0).expect("x px").0;

        let y_top = p.value_to_px(AxisId::Right, 4.0).expect("y px").0;
        let top = p
            .hit_test(PointCss { x: x0, y: y_top })
            .expect("top layer hit");
        assert_eq!(top.mark, b);
        assert!((top.y - 5.0).abs() < 1e-9, "drawn upper edge: {}", top.y);
        let edge = p.value_to_px(AxisId::Right, 5.0).expect("edge px").0;
        assert!((top.pos.y - edge).abs() < 1.0, "anchor {}", top.pos.y);
        assert!((top.pos.x - x0).abs() < 1.0, "anchor x {}", top.pos.x);

        let y_low = p.value_to_px(AxisId::Right, 1.0).expect("y px").0;
        let low = p
            .hit_test(PointCss { x: x0, y: y_low })
            .expect("lower layer hit");
        assert_eq!(low.mark, a);
        assert!((low.y - 2.0).abs() < 1e-9, "drawn upper edge: {}", low.y);
        let edge = p.value_to_px(AxisId::Right, 2.0).expect("edge px").0;
        assert!((low.pos.y - edge).abs() < 1.0, "anchor {}", low.pos.y);
    }
}
