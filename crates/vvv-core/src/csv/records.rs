// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Physical records: delimiter sniffing and quote-aware field splitting.

use crate::profile::FormatOptions;

/// One physical CSV record.
pub(super) struct Record {
    pub(super) line: usize,
    pub(super) fields: Vec<String>,
}

pub(super) fn split_fields(line: &str) -> Vec<&str> {
    let delimiter = if line.contains(',') {
        Some(',')
    } else if line.contains(';') {
        Some(';')
    } else {
        None
    };
    match delimiter {
        Some(delimiter) => line.split(delimiter).map(str::trim).collect(),
        None => line.split_whitespace().collect(),
    }
}

pub(super) fn resolve_delimiter(text: &str, format: &FormatOptions) -> Option<String> {
    if let Some(configured) = &format.delimiter {
        let decoded = configured.replace("\\t", "\t");
        if decoded.is_empty() || decoded == "space" {
            return None;
        }
        return Some(decoded);
    }
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(comment) = format.comment
            && line.starts_with(comment)
        {
            continue;
        }
        if line.contains(',') {
            return Some(",".to_string());
        }
        if line.contains(';') {
            return Some(";".to_string());
        }
        if line.contains('\t') {
            return Some("\t".to_string());
        }
        return None;
    }
    None
}

pub(super) fn collect_records(
    text: &str,
    format: &FormatOptions,
    delimiter: Option<&str>,
) -> Vec<Record> {
    let mut records = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let content = if format.trim { raw.trim() } else { raw };
        if content.trim().is_empty() {
            continue;
        }
        if let Some(comment) = format.comment
            && content.trim_start().starts_with(comment)
        {
            continue;
        }
        let mut fields = split_line(content, delimiter, format.quote);
        if format.trim {
            for field in &mut fields {
                let trimmed = field.trim().to_string();
                *field = trimmed;
            }
        }
        records.push(Record { line, fields });
    }
    records
}

fn split_line(line: &str, delimiter: Option<&str>, quote: Option<char>) -> Vec<String> {
    let Some(delimiter) = delimiter else {
        return line.split_whitespace().map(str::to_string).collect();
    };
    let delim: Vec<char> = delimiter.chars().collect();
    let chars: Vec<char> = line.chars().collect();
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut index = 0;

    while index < chars.len() {
        let ch = chars[index];
        if in_quotes {
            if Some(ch) == quote {
                // Doubled quote inside a quoted field is a literal quote.
                if chars.get(index + 1) == Some(&ch) {
                    current.push(ch);
                    index += 2;
                    continue;
                }
                in_quotes = false;
                index += 1;
            } else {
                current.push(ch);
                index += 1;
            }
        } else if Some(ch) == quote {
            in_quotes = true;
            index += 1;
        } else if chars[index..].starts_with(&delim) {
            fields.push(std::mem::take(&mut current));
            index += delim.len();
        } else {
            current.push(ch);
            index += 1;
        }
    }

    fields.push(current);
    fields
}
