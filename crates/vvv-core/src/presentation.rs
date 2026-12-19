// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Per-series presentation model: how a series is drawn.
//!
//! A [`Presentation`] is a first-party property of [`NamedSeries`], not a
//! global chart mode. A series without an explicit color keeps
//! [`Presentation::color`] at `None`; the chart layer then picks from
//! [`SERIES_PALETTE`] by series position. Enum variants expose stable tokens
//! ([`MarkKind::as_str`], [`LineStyle::as_str`], [`YAxis::as_str`]) so the
//! command parser and stored settings share one vocabulary; [`Color`] uses a
//! `#rrggbb` token for the same reason.
//!
//! [`ChartStyle`] holds the view-level axis chrome (ticks/labels, axis line and
//! grid) that is independent of any one series.

/// Default fraction of the chart height used by an auxiliary overlay.
pub const DEFAULT_OVERLAY_HEIGHT: f32 = 0.25;
/// Default fraction of the chart height used by an auxiliary pane.
pub const DEFAULT_PANE_HEIGHT: f32 = 0.25;
/// Minimum pane height in CSS px, matching the vendor drag clamp.
pub const MIN_PANE_HEIGHT_CSS: f32 = 24.0;
/// Pane separator thickness in CSS px used for height clamping.
pub const PANE_SEPARATOR_CSS: f32 = 1.0;

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Base sRGB colors for series, assigned in order.
///
/// This is the single source of the series palette: the `vvv-chart` theme maps
/// these tokens into the vendor `Rgba` type, so no vendor type leaks into the
/// core.
pub const SERIES_PALETTE: [Color; 8] = [
    Color::hex(0xFABD2E),
    Color::hex(0x8EC07C),
    Color::hex(0xD3869B),
    Color::hex(0xB8BB26),
    Color::hex(0x83A598),
    Color::hex(0xFE7F18),
    Color::hex(0xFB4934),
    Color::hex(0xEBDBB2),
];

/// An opaque sRGB color used by a series presentation.
///
/// The first-party color deliberately does not use the vendor `Rgba`; the
/// chart layer converts it when building vendor mark options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl Color {
    /// An opaque color from its channels.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// An opaque color from packed `0xRRGGBB`, mirroring the vendor helper.
    #[must_use]
    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xFF) as u8,
            g: ((rgb >> 8) & 0xFF) as u8,
            b: (rgb & 0xFF) as u8,
        }
    }

    /// The packed `0xRRGGBB` value.
    #[must_use]
    pub const fn to_rgb24(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    /// Stable token: `#rrggbb`, lowercase.
    #[must_use]
    pub fn to_token(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Parses the stable token produced by [`Color::to_token`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        let hex = token.strip_prefix('#')?;
        if hex.len() != 6 {
            return None;
        }
        u32::from_str_radix(hex, 16).ok().map(Self::hex)
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_token())
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let token = String::deserialize(deserializer)?;
        Self::from_token(&token)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown color `{token}`")))
    }
}

/// How a series is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MarkKind {
    /// Connected line.
    Line,
    /// Line filled down to the base value.
    Area,
    /// Unconnected points.
    Scatter,
    /// Vertical bars.
    Bars,
    /// OHLC candles.
    Candles,
    /// OHLC bars (open/high/low/close ticks).
    OhlcBars,
}

impl MarkKind {
    /// Stable token used by the command parser and stored settings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Area => "area",
            Self::Scatter => "scatter",
            Self::Bars => "bars",
            Self::Candles => "candles",
            Self::OhlcBars => "ohlc-bars",
        }
    }

    /// Parses the stable token produced by [`MarkKind::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token {
            "line" => Some(Self::Line),
            "area" => Some(Self::Area),
            "scatter" => Some(Self::Scatter),
            "bars" => Some(Self::Bars),
            "candles" => Some(Self::Candles),
            "ohlc-bars" | "ohlc" => Some(Self::OhlcBars),
            _ => None,
        }
    }
}

impl fmt::Display for MarkKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for MarkKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for MarkKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let token = String::deserialize(deserializer)?;
        Self::from_token(&token)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown mark kind `{token}`")))
    }
}

/// Line dash pattern for line-like marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineStyle {
    /// Continuous line.
    Solid,
    /// Dashed line.
    Dashed,
    /// Dotted line.
    Dotted,
}

impl LineStyle {
    /// Stable token used by the command parser and stored settings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dashed => "dashed",
            Self::Dotted => "dotted",
        }
    }

    /// Parses the stable token produced by [`LineStyle::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token {
            "solid" => Some(Self::Solid),
            "dashed" => Some(Self::Dashed),
            "dotted" => Some(Self::Dotted),
            _ => None,
        }
    }
}

impl fmt::Display for LineStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for LineStyle {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for LineStyle {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let token = String::deserialize(deserializer)?;
        Self::from_token(&token)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown line style `{token}`")))
    }
}

/// Vertical axis a series is measured against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum YAxis {
    /// Left vertical axis.
    Left,
    /// Right vertical axis.
    Right,
}

impl YAxis {
    /// Stable token used by the command parser and stored settings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// Parses the stable token produced by [`YAxis::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

impl fmt::Display for YAxis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for YAxis {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for YAxis {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let token = String::deserialize(deserializer)?;
        Self::from_token(&token)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown y axis `{token}`")))
    }
}

/// Axis chrome for one axis (X or a Y side).
///
/// Each field is `None` when the axis keeps its derived behavior (`auto`);
/// `Some` forces one aspect on that axis. The chart layer maps the X style
/// onto the horizontal axis and [`ChartStyle::left`]/[`ChartStyle::right`]
/// onto the two value axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AxisStyle {
    /// Ticks and labels; `None` keeps the per-axis default.
    pub visible: Option<bool>,
    /// Axis line, independent of ticks, labels and grid; `None` keeps the line
    /// hidden.
    pub line_visible: Option<bool>,
    /// Grid lines; `None` follows the axis kind on X and is on for Y.
    pub grid: Option<bool>,
}

/// Where OHLC volume is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VolumeMode {
    /// Drawn over the price plot.
    Overlay,
    /// Drawn in a separate chart pane.
    Pane,
    /// Hidden.
    Off,
}

impl VolumeMode {
    /// Stable token used by the command parser and stored settings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Overlay => "overlay",
            Self::Pane => "pane",
            Self::Off => "off",
        }
    }

    /// Parses the stable token produced by [`VolumeMode::as_str`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token {
            "overlay" => Some(Self::Overlay),
            "pane" => Some(Self::Pane),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

impl fmt::Display for VolumeMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for VolumeMode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for VolumeMode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let token = String::deserialize(deserializer)?;
        Self::from_token(&token)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown volume mode `{token}`")))
    }
}

/// Chart-level presentation shared by every series in a view.
///
/// Each axis carries its own [`AxisStyle`], so `view-style axes=` can target
/// one side without touching the others. Series keep their own
/// [`Presentation`]; this struct only covers view-level axis chrome and the
/// overlay height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartStyle {
    /// Horizontal (X) axis chrome.
    pub x: AxisStyle,
    /// Left value axis chrome.
    pub left: AxisStyle,
    /// Right value axis chrome.
    pub right: AxisStyle,
    /// Fraction of the chart height used by an auxiliary overlay
    /// (`0 < overlay_height < 1`).
    pub overlay_height: f32,
}

impl Default for ChartStyle {
    fn default() -> Self {
        Self {
            x: AxisStyle::default(),
            left: AxisStyle::default(),
            right: AxisStyle::default(),
            overlay_height: DEFAULT_OVERLAY_HEIGHT,
        }
    }
}

/// Chrome and height of one auxiliary chart pane.
///
/// The primary pane keeps its chrome in [`ChartStyle`]; auxiliary panes (now
/// the volume pane) carry their own right-axis chrome and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaneStyle {
    /// Right value axis chrome of this pane.
    pub right: AxisStyle,
    /// Fraction of the chart height used by this pane (`0 < height < 1`).
    pub height: f32,
}

impl Default for PaneStyle {
    fn default() -> Self {
        Self {
            right: AxisStyle::default(),
            height: DEFAULT_PANE_HEIGHT,
        }
    }
}

/// How one series is drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Presentation {
    /// Mark kind.
    pub mark: MarkKind,
    /// Explicit series color; `None` uses [`SERIES_PALETTE`] by series index.
    pub color: Option<Color>,
    /// Explicit down-candle color for OHLC marks; `None` keeps the theme's
    /// down color. Stored for non-OHLC series too and applied by the chart
    /// layer when a candle or bar supports it.
    #[serde(default)]
    pub down_color: Option<Color>,
    /// Line and stroke width in logical pixels.
    pub line_width: f32,
    /// Marker diameter in logical pixels for scatter marks; `None` keeps the
    /// vendor default. Independent of `line-width`, which no longer sizes
    /// scatter dots.
    pub marker_size: Option<f32>,
    /// Line dash pattern.
    pub line_style: LineStyle,
    /// Opacity of the fill for `area`, `bars` and `scatter`, 0 to 1; `None`
    /// keeps the per-mark default (`0.25` for `area`, otherwise opaque).
    /// Ignored by `line`, which has no fill.
    pub fill_alpha: Option<f32>,
    /// Base line that `area` and `bars` grow from (the vendor `base_value`).
    pub base: f64,
    /// Draw line and area edges as steps (horizontal to the next x, then
    /// vertical) instead of straight segments.
    pub step: bool,
    /// Vertical axis the series is measured against.
    pub y_axis: YAxis,
    /// Use a logarithmic value axis.
    pub log: bool,
    /// Stack name; `None` overlays the series instead of stacking it.
    pub stack: Option<String>,
    /// Whether the series is drawn.
    pub visible: bool,
    /// Fraction of a slot a bar fills; `None` keeps the vendor default.
    pub band: Option<f32>,
    /// Where OHLC volume is drawn; ignored by non-OHLC series.
    pub volume: VolumeMode,
}

impl Default for Presentation {
    fn default() -> Self {
        Self {
            mark: MarkKind::Line,
            color: None,
            down_color: None,
            line_width: 2.0,
            marker_size: None,
            line_style: LineStyle::Solid,
            // `area` defaults to 0.25; other fills are opaque.
            fill_alpha: None,
            base: 0.0,
            step: false,
            // The plot's primary value axis is the right one; `Left` is the
            // secondary axis for task 2.7.
            y_axis: YAxis::Right,
            log: false,
            stack: None,
            visible: true,
            band: None,
            volume: VolumeMode::Overlay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn default_presentation_leaves_color_to_the_palette() {
        let presentation = Presentation::default();
        assert_eq!(presentation.mark, MarkKind::Line);
        assert_eq!(presentation.color, None);
        assert_eq!(presentation.down_color, None);
        assert_eq!(presentation.line_width, 2.0);
        assert_eq!(presentation.marker_size, None);
        assert_eq!(presentation.line_style, LineStyle::Solid);
        assert_eq!(presentation.fill_alpha, None);
        assert_eq!(presentation.base, 0.0);
        assert!(!presentation.step);
        assert_eq!(presentation.y_axis, YAxis::Right);
        assert!(!presentation.log);
        assert_eq!(presentation.stack, None);
        assert!(presentation.visible);
        assert_eq!(presentation.band, None);
        assert_eq!(presentation.volume, VolumeMode::Overlay);
    }

    #[test]
    fn chart_style_defaults_to_auto() {
        let style = ChartStyle::default();
        let auto = AxisStyle::default();
        assert_eq!(style.x, auto);
        assert_eq!(style.left, auto);
        assert_eq!(style.right, auto);
        assert_eq!(style.overlay_height, 0.25);
        assert_eq!(auto.visible, None);
        assert_eq!(auto.line_visible, None);
        assert_eq!(auto.grid, None);
    }

    #[test]
    fn mark_kind_round_trips_through_its_token() {
        for kind in [
            MarkKind::Line,
            MarkKind::Area,
            MarkKind::Scatter,
            MarkKind::Bars,
            MarkKind::Candles,
            MarkKind::OhlcBars,
        ] {
            assert_eq!(MarkKind::from_token(kind.as_str()), Some(kind));
            assert_eq!(MarkKind::from_token(&kind.to_string()), Some(kind));
        }
        assert_eq!(MarkKind::from_token("candles"), Some(MarkKind::Candles));
        assert_eq!(MarkKind::from_token("ohlc"), Some(MarkKind::OhlcBars));
        assert_eq!(MarkKind::from_token("histogram"), None);
    }

    #[test]
    fn volume_mode_round_trips_through_its_token() {
        for mode in [VolumeMode::Overlay, VolumeMode::Pane, VolumeMode::Off] {
            assert_eq!(VolumeMode::from_token(mode.as_str()), Some(mode));
            assert_eq!(VolumeMode::from_token(&mode.to_string()), Some(mode));
        }
        assert_eq!(VolumeMode::from_token("true"), None);
    }

    #[test]
    fn line_style_round_trips_through_its_token() {
        for style in [LineStyle::Solid, LineStyle::Dashed, LineStyle::Dotted] {
            assert_eq!(LineStyle::from_token(style.as_str()), Some(style));
            assert_eq!(LineStyle::from_token(&style.to_string()), Some(style));
        }
        assert_eq!(LineStyle::from_token("dash-dot"), None);
    }

    #[test]
    fn y_axis_round_trips_through_its_token() {
        for axis in [YAxis::Left, YAxis::Right] {
            assert_eq!(YAxis::from_token(axis.as_str()), Some(axis));
            assert_eq!(YAxis::from_token(&axis.to_string()), Some(axis));
        }
        assert_eq!(YAxis::from_token("top"), None);
    }

    #[test]
    fn color_round_trips_through_its_token() {
        let color = Color::hex(0xFABD2E);
        assert_eq!(color.to_rgb24(), 0xFABD2E);
        assert_eq!(color.to_token(), "#fabd2e");
        assert_eq!(Color::from_token("#fabd2e"), Some(color));
        assert_eq!(Color::from_token("fabd2e"), None);
        assert_eq!(Color::from_token("#zzzzzz"), None);
    }

    #[test]
    fn presentation_round_trips_through_json() -> TestResult {
        let presentation = Presentation {
            mark: MarkKind::Candles,
            color: Some(Color::hex(0x8EC07C)),
            down_color: Some(Color::hex(0xFB4934)),
            line_width: 1.5,
            marker_size: Some(4.0),
            line_style: LineStyle::Dashed,
            fill_alpha: Some(0.5),
            base: 100.0,
            step: true,
            y_axis: YAxis::Right,
            log: true,
            stack: Some("volume".to_string()),
            visible: false,
            band: Some(0.6),
            volume: VolumeMode::Pane,
        };
        let json = serde_json::to_value(&presentation)?;
        assert_eq!(json["mark"], json!("candles"));
        assert_eq!(json["color"], json!("#8ec07c"));
        assert_eq!(json["down_color"], json!("#fb4934"));
        assert_eq!(json["marker_size"], json!(4.0));
        assert_eq!(json["line_style"], json!("dashed"));
        assert_eq!(json["y_axis"], json!("right"));
        assert_eq!(json["volume"], json!("pane"));
        assert!(
            json["band"]
                .as_f64()
                .is_some_and(|band| (band - 0.6).abs() < 1e-6),
            "band token: {}",
            json["band"]
        );

        let parsed: Presentation = serde_json::from_value(json)?;
        assert_eq!(parsed, presentation);
        Ok(())
    }

    #[test]
    fn partial_presentation_json_fills_missing_fields_from_defaults() -> TestResult {
        let parsed: Presentation = serde_json::from_str(r#"{"log":true}"#)?;
        assert!(parsed.log);
        assert_eq!(parsed.mark, MarkKind::Line);
        assert_eq!(parsed.color, None);
        assert_eq!(parsed.down_color, None);
        assert_eq!(parsed.marker_size, None);
        Ok(())
    }

    #[test]
    fn unknown_enum_tokens_are_rejected() {
        assert!(serde_json::from_value::<MarkKind>(json!("stars")).is_err());
        assert!(serde_json::from_value::<LineStyle>(json!("wavy")).is_err());
        assert!(serde_json::from_value::<YAxis>(json!("middle")).is_err());
        assert!(serde_json::from_value::<Color>(json!("fabd2e")).is_err());
    }
}
