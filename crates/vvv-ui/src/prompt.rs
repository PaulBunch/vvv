// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Modal command prompt state for the `egui` shell.
//!
//! This module is UI-state only: it filters the catalog from
//! [`vvv_core::command`] and tracks input, history, and selection. Dispatching
//! the submitted line is the caller's job, so no `eframe` window is required.

use vvv_core::command::{CommandSpec, catalog};

/// Contextual key hints shown in the footer (Helix-style).
pub const KEY_HINTS: [(&str, &str); 5] = [
    (":", "command"),
    ("+/-", "zoom"),
    ("0", "reset"),
    ("?", "help"),
    ("Esc", "cancel"),
];

/// The footer key hints for the current context.
#[must_use]
pub fn key_hints() -> &'static [(&'static str, &'static str)] {
    &KEY_HINTS
}

/// Filters the catalog for the command verb being typed.
///
/// Prefix matches come first, then substring matches across canonical names and
/// aliases. The query may include the leading `:`.
#[must_use]
pub fn filter_candidates(query: &str) -> Vec<&'static CommandSpec> {
    let verb = query
        .trim_start_matches(':')
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut matches: Vec<&'static CommandSpec> = catalog()
        .iter()
        .filter(|spec| starts_with(spec, &verb))
        .collect();
    for spec in catalog() {
        if !matches.contains(&spec) && contains(spec, &verb) {
            matches.push(spec);
        }
    }
    matches
}

fn starts_with(spec: &CommandSpec, verb: &str) -> bool {
    spec.name.starts_with(verb) || spec.aliases.iter().any(|alias| alias.starts_with(verb))
}

fn contains(spec: &CommandSpec, verb: &str) -> bool {
    spec.name.contains(verb) || spec.aliases.iter().any(|alias| alias.contains(verb))
}

/// State of the modal `:` command prompt.
#[derive(Debug, Default)]
pub struct CommandPrompt {
    active: bool,
    input: String,
    history: Vec<String>,
    history_index: Option<usize>,
    selected: usize,
}

impl CommandPrompt {
    /// A closed prompt with empty input and history.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the prompt is currently open.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Opens the prompt with empty input.
    pub fn activate(&mut self) {
        self.active = true;
        self.input.clear();
        self.history_index = None;
        self.selected = 0;
    }

    /// Closes the prompt and clears the draft.
    pub fn cancel(&mut self) {
        self.active = false;
        self.input.clear();
        self.history_index = None;
        self.selected = 0;
    }

    /// The current input line.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Replaces the input line and resets selection/history navigation.
    pub fn set_input(&mut self, input: impl Into<String>) {
        self.input = input.into();
        self.history_index = None;
        self.selected = 0;
    }

    /// Appends a printable character while the prompt is open.
    pub fn insert_char(&mut self, ch: char) {
        if self.active && !ch.is_control() {
            self.input.push(ch);
            self.history_index = None;
            self.selected = 0;
        }
    }

    /// Removes the last character while the prompt is open.
    pub fn backspace(&mut self) {
        if self.active {
            self.input.pop();
            self.selected = 0;
        }
    }

    /// Completion candidates for the current input.
    #[must_use]
    pub fn candidates(&self) -> Vec<&'static CommandSpec> {
        filter_candidates(&self.input)
    }

    /// Index of the highlighted candidate.
    #[must_use]
    pub fn selected_index(&self) -> usize {
        self.selected
    }

    /// Moves the highlight to the next candidate, wrapping around.
    pub fn select_next(&mut self) {
        let count = self.candidates().len();
        if count > 0 {
            self.selected = (self.selected + 1) % count;
        }
    }

    /// Moves the highlight to the previous candidate, wrapping around.
    pub fn select_previous(&mut self) {
        let count = self.candidates().len();
        if count > 0 {
            self.selected = (self.selected + count - 1) % count;
        }
    }

    /// The highlighted candidate.
    #[must_use]
    pub fn selected_candidate(&self) -> Option<&'static CommandSpec> {
        self.candidates().get(self.selected).copied()
    }

    /// Completes the command verb to the highlighted candidate, adding a space.
    pub fn accept_candidate(&mut self) {
        if let Some(spec) = self.selected_candidate() {
            self.input = format!("{} ", spec.name);
            self.history_index = None;
            self.selected = 0;
        }
    }

    /// Remembers a submitted line in the history (bounded to 100 entries).
    pub fn remember(&mut self, line: &str) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.history.len() == 100 {
            self.history.remove(0);
        }
        self.history.push(trimmed.to_string());
    }

    /// Recall history, oldest to newest.
    #[must_use]
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// Replaces the input with the previous history entry.
    pub fn history_previous(&mut self) -> Option<&str> {
        if self.history.is_empty() {
            return None;
        }
        let index = match self.history_index {
            Some(0) => 0,
            Some(current) => current - 1,
            None => self.history.len() - 1,
        };
        self.history_index = Some(index);
        self.input.clone_from(&self.history[index]);
        self.selected = 0;
        Some(&self.input)
    }

    /// Replaces the input with the next history entry, clearing past the newest.
    pub fn history_next(&mut self) -> Option<&str> {
        let current = self.history_index?;
        if current + 1 < self.history.len() {
            self.history_index = Some(current + 1);
            self.input.clone_from(&self.history[current + 1]);
            self.selected = 0;
            Some(&self.input)
        } else {
            self.history_index = None;
            self.input.clear();
            self.selected = 0;
            None
        }
    }

    /// Takes the submitted line, records it in history, and closes the prompt.
    ///
    /// Returns `None` for an empty draft.
    pub fn take_line(&mut self) -> Option<String> {
        let line = self.input.trim().to_string();
        self.cancel();
        if line.is_empty() {
            return None;
        }
        self.remember(&line);
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_matches_come_before_substring_matches() {
        let candidates = filter_candidates("o");
        assert_eq!(candidates.first().map(|spec| spec.name), Some("open"));
        assert!(candidates.iter().any(|spec| spec.name == "zoom"));
    }

    #[test]
    fn filters_by_substring_and_alias() {
        let candidates = filter_candidates("ve");
        assert!(candidates.iter().any(|spec| spec.name == "save"));

        let candidates = filter_candidates("?");
        assert_eq!(candidates.first().map(|spec| spec.name), Some("help"));
    }

    #[test]
    fn empty_query_lists_whole_catalog() {
        assert_eq!(
            filter_candidates("").len(),
            vvv_core::command::catalog().len()
        );
        assert_eq!(
            filter_candidates(":").len(),
            vvv_core::command::catalog().len()
        );
    }

    #[test]
    fn selection_wraps_around() {
        let mut prompt = CommandPrompt::new();
        prompt.set_input("o");
        let count = prompt.candidates().len();
        assert!(count > 1);
        assert_eq!(prompt.selected_index(), 0);
        prompt.select_previous();
        assert_eq!(prompt.selected_index(), count - 1);
        prompt.select_next();
        assert_eq!(prompt.selected_index(), 0);
    }

    #[test]
    fn accepting_candidate_completes_verb() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.set_input("he");
        prompt.accept_candidate();
        assert_eq!(prompt.input(), "help ");
    }

    #[test]
    fn history_browses_forward_and_back() {
        let mut prompt = CommandPrompt::new();
        prompt.remember("open data.csv");
        prompt.remember("status");
        assert_eq!(prompt.history_previous(), Some("status"));
        assert_eq!(prompt.history_previous(), Some("open data.csv"));
        assert_eq!(prompt.history_next(), Some("status"));
        assert_eq!(prompt.history_next(), None);
        assert_eq!(prompt.input(), "");
    }

    #[test]
    fn taking_line_records_history_and_closes() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.set_input("  status  ");
        assert_eq!(prompt.take_line().as_deref(), Some("status"));
        assert!(!prompt.is_active());
        assert_eq!(prompt.history(), ["status"]);

        prompt.activate();
        assert_eq!(prompt.take_line(), None);
        assert!(prompt.history()[0] == "status");
    }

    #[test]
    fn typing_requires_active_prompt() {
        let mut prompt = CommandPrompt::new();
        prompt.insert_char(':');
        assert_eq!(prompt.input(), "");
        prompt.activate();
        prompt.insert_char(':');
        prompt.insert_char('q');
        assert_eq!(prompt.input(), ":q");
        prompt.backspace();
        assert_eq!(prompt.input(), ":");
    }

    #[test]
    fn key_hints_cover_core_bindings() {
        assert!(key_hints().contains(&(":", "command")));
        assert!(key_hints().contains(&("?", "help")));
    }
}
