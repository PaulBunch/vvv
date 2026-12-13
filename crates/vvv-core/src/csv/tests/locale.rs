// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Numeric locale handling: decimal separators and thousands grouping.

use crate::Point;
use crate::csv::{CsvError, parse_with_profile};
use crate::profile::{FormatOptions, ParsingProfile};

use super::support::{TestResult, first_series, locale_profile, numeric_profile};

#[test]
fn profile_number_locale_accepts_decimal_comma() -> TestResult {
    let profile = ParsingProfile {
        format: FormatOptions {
            delimiter: Some(";".to_string()),
            ..FormatOptions::default()
        },
        number_locale: Some("ru-RU".to_string()),
        ..numeric_profile("x", "y")
    };
    let result = parse_with_profile("x;y\n1,5;2,5\n", &profile)?;
    assert_eq!(first_series(&result).points(), [Point { x: 1.5, y: 2.5 }]);
    Ok(())
}

#[test]
fn profile_number_locale_dot_decimal_drops_thousands_comma() -> TestResult {
    let result = parse_with_profile("x;y\n1,234.56;2\n", &locale_profile("en-US"))?;
    assert_eq!(
        first_series(&result).points(),
        [Point { x: 1234.56, y: 2.0 }]
    );
    Ok(())
}

#[test]
fn profile_number_locale_comma_decimal_handles_thousands_dot() -> TestResult {
    let profile = locale_profile("ru-RU");
    let result = parse_with_profile("x;y\n1.234,56;2\n", &profile)?;
    assert_eq!(
        first_series(&result).points(),
        [Point { x: 1234.56, y: 2.0 }]
    );

    let result = parse_with_profile("x;y\n1,5;2\n", &profile)?;
    assert_eq!(first_series(&result).points(), [Point { x: 1.5, y: 2.0 }]);
    Ok(())
}

#[test]
fn profile_without_number_locale_keeps_strict_dot_decimal() {
    let profile = ParsingProfile {
        format: FormatOptions {
            delimiter: Some(";".to_string()),
            ..FormatOptions::default()
        },
        ..numeric_profile("x", "y")
    };
    let error = parse_with_profile("x;y\n1,234.56;2\n", &profile).err();
    assert!(matches!(
        error,
        Some(CsvError::Parse {
            line: 2,
            column: 1,
            ..
        })
    ));
}

#[test]
fn profile_number_locale_rejects_bad_thousands_grouping() {
    let error = parse_with_profile("x;y\n1,5;2\n", &locale_profile("en-US")).err();
    assert!(matches!(
        error,
        Some(CsvError::Parse {
            line: 2,
            column: 1,
            ..
        })
    ));

    let error = parse_with_profile("x;y\n1.23,45;2\n", &locale_profile("ru-RU")).err();
    assert!(matches!(
        error,
        Some(CsvError::Parse {
            line: 2,
            column: 1,
            ..
        })
    ));
}
