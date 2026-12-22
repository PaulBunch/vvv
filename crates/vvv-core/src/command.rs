// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Unified command surface: AST, parser, static catalog, and execution.
//!
//! The same parser and executor serve the terminal CLI (`vvv-app`), the
//! in-GUI command prompt (`vvv-ui`), and later MCP.

mod annotations;
mod catalog;
mod chart;
mod cursor;
mod data;
mod exec;
mod options;
mod query;
mod series;
mod syntax;
mod viewport;
mod views;

#[cfg(test)]
mod tests;

pub use catalog::{
    Availability, CATALOG, Category, CommandSpec, OptionSpec, PositionalSpec, SelectorSpec,
    TargetClass, ValueKind, catalog, find,
};
pub use syntax::{
    Command, CommandError, CommandOutput, DatasetListEntry, DatasetListReport, Effects, HelpReport,
    Payload, SeriesListEntry, SeriesListReport, StatusReport, ViewListEntry, ViewListReport, parse,
    split_sequence,
};
