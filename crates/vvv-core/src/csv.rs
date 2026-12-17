// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Minimal CSV loader for local numeric series.
//!
//! The no-profile path ([`parse`] / [`load`]) keeps the Stage 1 behavior: each
//! non-empty line that does not start with `#` is one point, the delimiter is
//! `,`, `;`, or whitespace, and a first row with no numeric field is a header.
//!
//! The profile path ([`parse_with_profile`]) honors a
//! [`ParsingProfile`](crate::profile::ParsingProfile): delimiter, quote,
//! comment, trim, header detection, the datetime template / zone / epoch from
//! `datetime`, and the `abort` / `ignore` error policy.
//! Malformed rows carry `line`, `column`, the offending value and a message;
//! `ignore` collects a bounded summary instead of silently yielding `NaN`.
//!
//! shortcut: quoted fields may contain delimiters and doubled quotes but not
//! embedded newlines; add streaming records when such files appear.

mod error;
mod layout;
mod load;
mod records;
mod values;

pub use self::error::{CsvError, MAX_DETAILED_ERRORS, ParseSummary, ProfileParse, RowError};
pub use self::layout::resolve_column_ref;
pub(crate) use self::load::{
    apply_mapping_to_raw, apply_mapping_to_table, detect_auto_mapping, parse_table_only,
    raw_from_table, raw_table_data, validate_raw,
};
pub use self::load::{
    load, load_with_profile, load_with_table, parse, parse_with_profile, parse_with_table,
};

#[cfg(test)]
mod tests;
