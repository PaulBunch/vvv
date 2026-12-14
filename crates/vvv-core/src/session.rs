// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Minimal research-session file: viewport plus logical annotations.
//!
//! The format is line-based and uses the stable [`Anchor`] tokens, never raw
//! row indices:
//!
//! ```text
//! vvv-session 1
//! viewport <x_min> <x_max> <y_min> <y_max>
//! axis <x|left|right> <auto|manual> <min> <max>
//! vline <anchor> label=<text>
//! hline <y> axis=<left|right> label=<text>
//! zone <anchor> <anchor> label=<text>
//! ```
//!
//! Older sessions carry only `viewport`; their axes load as manual ranges.
//!
//! Text fields are percent-encoded for whitespace, `%` and control
//! characters, so labels and category keys may contain spaces or newlines.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{
    Anchor, Annotation, AxisView, CoreState, ViewAxis, ViewMode, ViewState, Viewport, YAxis,
};

const HEADER: &str = "vvv-session 1";

/// Error from reading or writing a session file.
#[derive(Debug)]
pub enum SessionError {
    /// The file could not be read or written.
    Io {
        /// Path that failed.
        path: PathBuf,
        /// Operating-system error message.
        message: String,
    },
    /// A line could not be parsed.
    Parse {
        /// 1-based line number.
        line: usize,
        /// What was wrong on that line.
        message: String,
    },
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "cannot access {}: {message}", path.display()),
            Self::Parse { line, message } => write!(f, "line {line}: {message}"),
        }
    }
}

impl std::error::Error for SessionError {}

/// Writes the current viewport and annotations to `path`.
///
/// # Errors
///
/// [`SessionError::Io`] when the file cannot be written.
pub fn save(state: &CoreState, path: &Path) -> Result<(), SessionError> {
    let mut text = String::new();
    text.push_str(HEADER);
    text.push('\n');
    let view = state.view_state();
    let viewport = view.viewport();
    text.push_str(&format!(
        "viewport {} {} {} {}\n",
        viewport.x_min, viewport.x_max, viewport.y_min, viewport.y_max
    ));
    for (name, axis) in [("x", view.x), ("left", view.left), ("right", view.right)] {
        text.push_str(&format!(
            "axis {name} {} {} {}\n",
            axis.mode.as_str(),
            axis.min,
            axis.max
        ));
    }
    for annotation in &state.annotations {
        match annotation {
            Annotation::VerticalLine { x, label } => text.push_str(&format!(
                "vline {} label={}\n",
                encode(&x.to_token()),
                encode_option(label)
            )),
            Annotation::HorizontalLine { y, axis, label } => text.push_str(&format!(
                "hline {y} axis={} label={}\n",
                axis.as_str(),
                encode_option(label)
            )),
            Annotation::Zone { x1, x2, label } => text.push_str(&format!(
                "zone {} {} label={}\n",
                encode(&x1.to_token()),
                encode(&x2.to_token()),
                encode_option(label)
            )),
        }
    }
    fs::write(path, text).map_err(|error| SessionError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

/// Reads a session file into `state`.
///
/// The state is changed only when the whole file parses. The desired viewport
/// and annotation revisions are bumped so the UI reapplies them.
///
/// # Errors
///
/// [`SessionError::Io`] when the file cannot be read, or
/// [`SessionError::Parse`] for an unsupported header, invalid numbers, or
/// malformed annotation lines.
pub fn load(state: &mut CoreState, path: &Path) -> Result<(), SessionError> {
    let text = fs::read_to_string(path).map_err(|error| SessionError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;

    let mut version_seen = false;
    let mut viewport = None;
    let mut axis_views: [Option<AxisView>; 3] = [None, None, None];
    let mut annotations = Vec::new();

    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !version_seen {
            if trimmed != HEADER {
                return Err(parse_error(line, "unsupported session header"));
            }
            version_seen = true;
            continue;
        }

        let mut fields = trimmed.split_whitespace();
        match fields.next() {
            Some("viewport") => {
                let parsed = parse_viewport(&mut fields, line)?;
                if viewport.replace(parsed).is_some() {
                    return Err(parse_error(line, "duplicate viewport"));
                }
            }
            Some("axis") => {
                let id = fields
                    .next()
                    .ok_or_else(|| parse_error(line, "missing axis id"))?;
                let axis = ViewAxis::from_token(id)
                    .ok_or_else(|| parse_error(line, format!("unknown axis `{id}`")))?;
                let mode_raw = fields
                    .next()
                    .ok_or_else(|| parse_error(line, "missing axis mode"))?;
                let mode = ViewMode::from_token(mode_raw)
                    .ok_or_else(|| parse_error(line, format!("unknown axis mode `{mode_raw}`")))?;
                let min = parse_number(fields.next(), line, "axis min")?;
                let max = parse_number(fields.next(), line, "axis max")?;
                ensure_end(&mut fields, line)?;
                if min >= max {
                    return Err(parse_error(line, "axis bounds must increase"));
                }
                let slot = axis_slot(axis);
                if axis_views[slot]
                    .replace(AxisView { mode, min, max })
                    .is_some()
                {
                    return Err(parse_error(line, "duplicate axis record"));
                }
            }
            Some("vline") => {
                let x = parse_anchor(fields.next(), line)?;
                let label = parse_label(fields.next(), line)?;
                ensure_end(&mut fields, line)?;
                annotations.push(Annotation::VerticalLine { x, label });
            }
            Some("hline") => {
                let y = parse_number(fields.next(), line, "y")?;
                let field = fields.next();
                let (axis, label_field) = match field {
                    Some(token) if token.starts_with("axis=") => {
                        let raw = token.strip_prefix("axis=").unwrap_or(token);
                        let axis = YAxis::from_token(raw).ok_or_else(|| {
                            parse_error(line, format!("invalid hline axis `{raw}`"))
                        })?;
                        (axis, fields.next())
                    }
                    other => (YAxis::Right, other),
                };
                let label = parse_label(label_field, line)?;
                ensure_end(&mut fields, line)?;
                annotations.push(Annotation::HorizontalLine { y, axis, label });
            }
            Some("zone") => {
                let x1 = parse_anchor(fields.next(), line)?;
                let x2 = parse_anchor(fields.next(), line)?;
                let label = parse_label(fields.next(), line)?;
                ensure_end(&mut fields, line)?;
                annotations.push(Annotation::Zone { x1, x2, label });
            }
            Some(other) => {
                return Err(parse_error(line, format!("unknown record `{other}`")));
            }
            None => {}
        }
    }

    if !version_seen {
        return Err(parse_error(1, "missing session header"));
    }
    let viewport = viewport.ok_or_else(|| parse_error(1, "missing viewport record"))?;

    // Old sessions only carry `viewport`; new ones add explicit per-axis
    // records. Missing axis records fall back to that viewport.
    let mut view = ViewState::from_viewport_manual(viewport);
    if let Some(x) = axis_views[0] {
        view.x = x;
    }
    if let Some(left) = axis_views[1] {
        view.left = left;
    }
    if let Some(right) = axis_views[2] {
        view.right = right;
    }

    state.view = view;
    state.annotations = annotations;
    state.viewport_revision = state.viewport_revision.wrapping_add(1);
    state.annotations_generation = state.annotations_generation.wrapping_add(1);
    Ok(())
}

/// Slot in the per-axis record array: X, Left, Right.
const fn axis_slot(axis: ViewAxis) -> usize {
    match axis {
        ViewAxis::X => 0,
        ViewAxis::Left => 1,
        ViewAxis::Right => 2,
    }
}

fn parse_viewport(
    fields: &mut std::str::SplitWhitespace<'_>,
    line: usize,
) -> Result<Viewport, SessionError> {
    let viewport = Viewport {
        x_min: parse_number(fields.next(), line, "x_min")?,
        x_max: parse_number(fields.next(), line, "x_max")?,
        y_min: parse_number(fields.next(), line, "y_min")?,
        y_max: parse_number(fields.next(), line, "y_max")?,
    };
    ensure_end(fields, line)?;
    if viewport.x_min >= viewport.x_max || viewport.y_min >= viewport.y_max {
        return Err(parse_error(line, "viewport bounds must increase"));
    }
    Ok(viewport)
}

fn parse_number(field: Option<&str>, line: usize, what: &str) -> Result<f64, SessionError> {
    let raw = field.ok_or_else(|| parse_error(line, format!("missing {what}")))?;
    let value = raw
        .parse::<f64>()
        .map_err(|_| parse_error(line, format!("invalid {what} `{raw}`")))?;
    if !value.is_finite() {
        return Err(parse_error(line, format!("non-finite {what}")));
    }
    Ok(value)
}

fn parse_anchor(field: Option<&str>, line: usize) -> Result<Anchor, SessionError> {
    let raw = field.ok_or_else(|| parse_error(line, "missing anchor"))?;
    let decoded = decode(raw, line)?;
    Anchor::from_token(&decoded)
        .ok_or_else(|| parse_error(line, format!("invalid anchor `{decoded}`")))
}

fn parse_label(field: Option<&str>, line: usize) -> Result<Option<String>, SessionError> {
    let raw = field.ok_or_else(|| parse_error(line, "missing label field"))?;
    let value = raw
        .strip_prefix("label=")
        .ok_or_else(|| parse_error(line, "missing label field"))?;
    if value.is_empty() {
        return Ok(None);
    }
    decode(value, line).map(Some)
}

fn ensure_end(fields: &mut std::str::SplitWhitespace<'_>, line: usize) -> Result<(), SessionError> {
    if fields.next().is_some() {
        return Err(parse_error(line, "unexpected trailing fields"));
    }
    Ok(())
}

fn parse_error(line: usize, message: impl Into<String>) -> SessionError {
    SessionError::Parse {
        line,
        message: message.into(),
    }
}

fn encode_option(label: &Option<String>) -> String {
    label.as_deref().map_or_else(String::new, encode)
}

fn encode(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch == '%' || ch.is_whitespace() || ch.is_control() {
            let mut buf = [0_u8; 4];
            for byte in ch.encode_utf8(&mut buf).bytes() {
                out.push('%');
                out.push_str(&format!("{byte:02X}"));
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn decode(value: &str, line: usize) -> Result<String, SessionError> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = bytes
                .get(index + 1)
                .and_then(|byte| hex(*byte))
                .ok_or_else(|| parse_error(line, "invalid percent escape"))?;
            let low = bytes
                .get(index + 2)
                .and_then(|byte| hex(*byte))
                .ok_or_else(|| parse_error(line, "invalid percent escape"))?;
            out.push((high << 4) | low);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).map_err(|_| parse_error(line, "invalid UTF-8 escape"))
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("vvv-session-{}-{name}.vvv", std::process::id()))
    }

    #[test]
    fn round_trips_viewport_and_typed_anchors() -> TestResult {
        let mut state = CoreState::new();
        state.execute("range 1.5 9.5")?;
        state.execute("vline 2.5 label=\"Entry zone\"")?;
        state.execute("hline 3")?;
        state.execute("zone 4 6 label=\"Band\"")?;
        state.annotations.push(Annotation::VerticalLine {
            x: Anchor::Category("Q1 north".to_string()),
            label: Some("category\nlabel %".to_string()),
        });

        let path = temp_path("roundtrip");
        let expected_annotations = state.annotations().to_vec();
        let expected_viewport = state.viewport();
        save(&state, &path)?;

        let mut loaded = CoreState::new();
        loaded.execute("range 0 1")?;
        load(&mut loaded, &path)?;
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.annotations(), expected_annotations.as_slice());
        assert_eq!(loaded.viewport(), expected_viewport);
        assert!(loaded.annotations_generation() > 0);
        assert!(loaded.viewport_revision() > 0);
        Ok(())
    }

    #[test]
    fn round_trips_per_axis_modes_and_ranges() -> TestResult {
        let mut state = CoreState::new();
        state.execute("range 1 5")?;
        state.execute("range-mode axis=x mode=auto")?;
        state.execute("range 10 20 axis=left")?;
        state.execute("range 30 40 axis=right")?;
        state.execute("range-mode axis=right mode=auto")?;
        state.execute("hline 3 axis=left label=left")?;

        let path = temp_path("axes");
        save(&state, &path)?;

        let mut loaded = CoreState::new();
        load(&mut loaded, &path)?;
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.view_state(), state.view_state());
        assert_eq!(loaded.annotations(), state.annotations());
        Ok(())
    }

    #[test]
    fn reads_an_old_session_without_axis_records() -> TestResult {
        let path = temp_path("old");
        fs::write(
            &path,
            "vvv-session 1\nviewport 1 9 -2 2\nhline 3 label=old\n",
        )?;
        let mut state = CoreState::new();
        load(&mut state, &path)?;
        let _ = fs::remove_file(&path);

        assert_eq!(state.axis_view(ViewAxis::X).mode, ViewMode::Manual);
        assert_eq!(state.axis_view(ViewAxis::Right).mode, ViewMode::Manual);
        assert_eq!(state.axis_view(ViewAxis::Left).mode, ViewMode::Auto);
        assert_eq!(
            state.annotations(),
            [Annotation::HorizontalLine {
                y: 3.0,
                axis: YAxis::Right,
                label: Some("old".to_string()),
            }]
        );
        Ok(())
    }

    #[test]
    fn rejects_unknown_header() -> TestResult {
        let path = temp_path("header");
        fs::write(&path, "vvv-session 2\nviewport 0 1 0 1\n")?;
        let mut state = CoreState::new();
        let error = load(&mut state, &path);
        let _ = fs::remove_file(&path);
        assert!(matches!(error, Err(SessionError::Parse { line: 1, .. })));
        Ok(())
    }
}
