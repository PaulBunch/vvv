// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! First-party chart layer bridging `vvv-core` and the rendering engine.

pub mod chart_view;
pub mod plot_view;
pub mod render;
pub mod theme;

pub use chart_view::ChartView;
pub use plot_view::PlotView;
pub use render::{Backend, ChartGpu, ChartRenderer};

/// The single mono family for the UI and the chart text engine.
///
/// Lilex Regular 2.630, SIL Open Font License 1.1
/// (`assets/fonts/OFL.txt`). The renderer loads it as text-engine font 1, on
/// top of the bundled ASCII font 0.
pub const MONO_FONT: &[u8] = include_bytes!("../assets/fonts/Lilex-Regular.ttf");
