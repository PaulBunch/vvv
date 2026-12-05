// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! First-party chart layer bridging `vvv-core` and the rendering engine.

pub mod plot_view;
pub mod render;
pub mod theme;

pub use plot_view::PlotView;
pub use render::{Backend, ChartRenderer};
