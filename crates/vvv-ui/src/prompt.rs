// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Modal command prompt state for the `egui` shell.
//!
//! This module is UI-state only: it filters the catalog from
//! [`vvv_core::command`] and tracks input, history, and selection. Dispatching
//! the submitted line is the caller's job, so no `eframe` window is required.
//!
//! The input buffer stores the command text without the leading `:`. The UI
//! draws that glyph separately, so it can never be deleted with `Backspace`.

use vvv_core::CoreState;
use vvv_core::command::{CommandSpec, catalog, find};

/// Why a command cannot run against the current [`CoreState`], or `None` when
/// the command is currently usable.
///
/// Unavailable commands stay visible and selectable; the reason is shown in
/// the Level-2 card and the core still reports an error on execution.
#[must_use]
pub fn availability(spec: &CommandSpec, core: &CoreState) -> Option<&'static str> {
    spec.unavailable_reason(core)
}

/// Filters and ranks the catalog for the command text being typed.
///
/// Matching priority (first match wins):
/// 1. prefix on the canonical name,
/// 2. prefix on any alias,
/// 3. substring on the canonical name or any alias.
///
/// An empty query returns the whole catalog in catalog order. Ties keep catalog
/// order.
#[must_use]
pub fn filter_candidates(query: &str) -> Vec<&'static CommandSpec> {
    let verb = query
        .trim_start_matches(':')
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();

    if verb.is_empty() {
        return catalog().iter().collect();
    }

    let mut ranked: Vec<(u8, usize, &'static CommandSpec)> = catalog()
        .iter()
        .enumerate()
        .filter_map(|(index, spec)| rank(spec, &verb).map(|tier| (tier, index, spec)))
        .collect();
    ranked.sort_by_key(|(tier, index, _)| (*tier, *index));
    ranked.into_iter().map(|(_, _, spec)| spec).collect()
}

fn rank(spec: &CommandSpec, verb: &str) -> Option<u8> {
    if spec.name.starts_with(verb) {
        Some(0)
    } else if spec.aliases.iter().any(|alias| alias.starts_with(verb)) {
        Some(1)
    } else if spec.name.contains(verb) || spec.aliases.iter().any(|alias| alias.contains(verb)) {
        Some(2)
    } else {
        None
    }
}

/// State of the modal `:` command prompt.
#[derive(Debug, Default)]
pub struct CommandPrompt {
    active: bool,
    input: String,
    history: Vec<String>,
    history_index: Option<usize>,
    /// `None` until the user navigates the list, so no row is highlighted
    /// merely because the prompt opened or the input changed.
    selected: Option<usize>,
    /// Snapshot of the candidate list while `Tab` cycling is in progress. The
    /// snapshot keeps the popup stable even though every substitution changes
    /// the filter input. Any text edit clears it.
    completion: Option<Vec<&'static CommandSpec>>,
    /// The Level-2 card was opened by an explicit `Tab`/`Shift+Tab` cycle.
    /// Plain text edits clear it; an exact command or alias match still opens
    /// the card without navigation.
    details: bool,
    /// The next command-input render should move the caret to the end.
    /// `Tab`/`Shift+Tab` substitutions and ghost acceptance set it.
    caret_to_end: bool,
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

    /// Opens the prompt with an empty input buffer.
    pub fn activate(&mut self) {
        self.active = true;
        self.input.clear();
        self.history_index = None;
        self.selected = None;
        self.completion = None;
        self.details = false;
        self.caret_to_end = false;
    }

    /// Closes the prompt and clears the draft.
    pub fn cancel(&mut self) {
        self.active = false;
        self.input.clear();
        self.history_index = None;
        self.selected = None;
        self.completion = None;
        self.details = false;
        self.caret_to_end = false;
    }

    /// The current command line (without the leading `:`).
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Replaces the input line and resets completion/history navigation.
    pub fn set_input(&mut self, input: impl Into<String>) {
        self.input = input.into();
        self.history_index = None;
        self.selected = None;
        self.completion = None;
        self.details = false;
        self.caret_to_end = false;
    }

    /// Appends a printable character while the prompt is open.
    pub fn insert_char(&mut self, ch: char) {
        if self.active && !ch.is_control() {
            self.input.push(ch);
            self.history_index = None;
            self.selected = None;
            self.completion = None;
            self.details = false;
            self.caret_to_end = false;
        }
    }

    /// Appends pasted text while the prompt is open.
    ///
    /// The command line is single-line, so `\r` and `\n` are folded into
    /// spaces. Like [`Self::insert_char`], this resets history navigation and
    /// the Tab-completion snapshot. The UI inserts at the text cursor through
    /// its `TextEdit` and syncs via [`Self::set_input`]; this method is for
    /// paste paths driven by the command bar itself.
    pub fn insert_text(&mut self, text: &str) {
        if self.active && !text.is_empty() {
            let single_line = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
            self.input.push_str(&single_line);
            self.history_index = None;
            self.selected = None;
            self.completion = None;
            self.details = false;
            self.caret_to_end = false;
        }
    }

    /// Removes the last character while the prompt is open.
    ///
    /// The leading `:` is drawn by the UI and is not in the buffer, so pressing
    /// `Backspace` on an empty buffer never removes it.
    pub fn backspace(&mut self) {
        if self.active {
            self.input.pop();
            self.history_index = None;
            self.selected = None;
            self.completion = None;
            self.details = false;
            self.caret_to_end = false;
        }
    }

    /// Candidates for the current input, or the stable snapshot while cycling.
    #[must_use]
    pub fn candidates(&self) -> Vec<&'static CommandSpec> {
        match &self.completion {
            Some(list) => list.clone(),
            None => filter_candidates(&self.input),
        }
    }

    /// Index of the highlighted candidate, or `None` before navigation.
    #[must_use]
    pub fn selected_index(&self) -> Option<usize> {
        self.selected
    }

    /// Moves the highlight to the next candidate without touching the input.
    pub fn select_next(&mut self) {
        let count = self.candidates().len();
        if count > 0 {
            self.selected = Some(self.selected.map_or(0, |index| (index + 1) % count));
        }
    }

    /// Moves the highlight to the previous candidate without touching the input.
    pub fn select_previous(&mut self) {
        let count = self.candidates().len();
        if count > 0 {
            self.selected = Some(
                self.selected
                    .map_or(count - 1, |index| (index + count - 1) % count),
            );
        }
    }

    /// The highlighted candidate.
    #[must_use]
    pub fn selected_candidate(&self) -> Option<&'static CommandSpec> {
        self.selected
            .and_then(|index| self.candidates().get(index).copied())
    }

    /// Selects the next candidate and substitutes its canonical name into the
    /// input, keeping any arguments typed after the verb.
    pub fn cycle_next(&mut self) {
        if !self.active {
            return;
        }
        let list = self.candidates();
        if list.is_empty() {
            return;
        }
        if self.completion.is_some() {
            self.selected = Some(self.selected.map_or(0, |index| (index + 1) % list.len()));
        } else {
            self.selected = Some(0);
            self.completion = Some(list);
        }
        self.apply_selected();
        self.details = true;
    }

    /// Selects the previous candidate and substitutes its canonical name into
    /// the input. The first `Shift+Tab` starts at the last candidate.
    pub fn cycle_previous(&mut self) {
        if !self.active {
            return;
        }
        let list = self.candidates();
        if list.is_empty() {
            return;
        }
        if self.completion.is_some() {
            self.selected = Some(self.selected.map_or(list.len() - 1, |index| {
                (index + list.len() - 1) % list.len()
            }));
        } else {
            self.selected = Some(list.len() - 1);
            self.completion = Some(list);
        }
        self.apply_selected();
        self.details = true;
    }

    fn apply_selected(&mut self) {
        let Some(spec) = self.selected_candidate() else {
            return;
        };
        let rest = self
            .input
            .split_once(char::is_whitespace)
            .map_or("", |(_, rest)| rest.trim_start());
        let next = if rest.is_empty() {
            spec.name.to_string()
        } else {
            format!("{} {}", spec.name, rest)
        };
        self.history_index = None;
        self.replace_input_at_end(&next);
    }

    /// Replaces the input and asks the next render to put the caret after the
    /// new text. Shared by `Tab`/`Shift+Tab` substitution and history recall;
    /// callers keep their own selection/completion state.
    fn replace_input_at_end(&mut self, input: &str) {
        self.input.clear();
        self.input.push_str(input);
        self.caret_to_end = true;
    }

    /// The command to describe in the Level-2 card.
    ///
    /// The card opens only after the user cycles candidates with `Tab` or
    /// `Shift+Tab`, or when the typed verb is an exact canonical name or alias.
    /// Merely opening the prompt or typing a prefix does not open it.
    #[must_use]
    pub fn highlighted(&self) -> Option<&'static CommandSpec> {
        if self.details {
            return self.selected_candidate();
        }
        let verb = self.input.split_whitespace().next().unwrap_or("");
        if verb.is_empty() {
            return None;
        }
        find(verb)
    }

    /// The untyped suffix of the best candidate for the typed verb.
    ///
    /// Ghost text follows the canonical name only: an alias prefix such as
    /// `ca` does not produce a suffix, because appending it would not spell
    /// the command. No ghost is shown while cycling or after a space, so
    /// arguments and paste stay untouched.
    #[must_use]
    pub fn ghost(&self) -> Option<&'static str> {
        let spec = self.ghost_spec()?;
        spec.name
            .get(self.input.len()..)
            .filter(|suffix| !suffix.is_empty())
    }

    /// Completes the typed verb with the ghost suffix.
    pub fn accept_ghost(&mut self) -> Option<&str> {
        let spec = self.ghost_spec()?;
        spec.name
            .get(self.input.len()..)
            .filter(|suffix| !suffix.is_empty())?;
        self.input.clear();
        self.input.push_str(spec.name);
        self.history_index = None;
        self.selected = None;
        self.completion = None;
        self.details = false;
        self.caret_to_end = true;
        Some(&self.input)
    }

    /// Whether the next render should put the caret at the end, consuming the
    /// request.
    pub fn take_caret_to_end(&mut self) -> bool {
        std::mem::take(&mut self.caret_to_end)
    }

    fn ghost_spec(&self) -> Option<&'static CommandSpec> {
        if !self.active || self.completion.is_some() || self.input.is_empty() {
            return None;
        }
        if self.input.contains(char::is_whitespace) {
            return None;
        }
        let spec = filter_candidates(&self.input).into_iter().next()?;
        let prefix = spec.name.get(..self.input.len())?;
        prefix.eq_ignore_ascii_case(&self.input).then_some(spec)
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
        let line = self.history[index].clone();
        self.history_index = Some(index);
        self.selected = None;
        self.completion = None;
        self.details = false;
        self.replace_input_at_end(&line);
        Some(&self.input)
    }

    /// Replaces the input with the next history entry, clearing past the newest.
    pub fn history_next(&mut self) -> Option<&str> {
        let current = self.history_index?;
        if current + 1 < self.history.len() {
            let index = current + 1;
            let line = self.history[index].clone();
            self.history_index = Some(index);
            self.selected = None;
            self.completion = None;
            self.details = false;
            self.replace_input_at_end(&line);
            Some(&self.input)
        } else {
            self.history_index = None;
            self.input.clear();
            self.selected = None;
            self.completion = None;
            self.details = false;
            self.caret_to_end = false;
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

    fn spec(name: &'static str) -> Option<&'static CommandSpec> {
        catalog().iter().find(|spec| spec.name == name)
    }

    #[test]
    fn prefix_matches_come_before_substring_matches() {
        let candidates = filter_candidates("o");
        assert_eq!(candidates.first().map(|spec| spec.name), Some("open"));
        assert!(candidates.iter().any(|spec| spec.name == "zoom"));
        let open = candidates.iter().position(|spec| spec.name == "open");
        let zoom = candidates.iter().position(|spec| spec.name == "zoom");
        assert!(matches!((open, zoom), (Some(open), Some(zoom)) if open < zoom));
    }

    #[test]
    fn alias_prefix_ranks_before_substring() {
        let candidates = filter_candidates("ca");
        assert_eq!(
            candidates.first().map(|spec| spec.name),
            Some("clear-annotations")
        );
    }

    #[test]
    fn filters_by_substring_and_alias() {
        let candidates = filter_candidates("ve");
        assert_eq!(
            candidates.first().map(|spec| spec.name),
            Some("profile-save")
        );

        let candidates = filter_candidates("?");
        assert_eq!(candidates.first().map(|spec| spec.name), Some("help"));
    }

    #[test]
    fn empty_query_lists_catalog_in_order() {
        let candidates = filter_candidates("");
        assert_eq!(candidates.len(), catalog().len());
        assert_eq!(candidates.first().map(|spec| spec.name), Some("open"));
        assert_eq!(filter_candidates(":").len(), catalog().len());
    }

    #[test]
    fn selection_wraps_around() {
        let mut prompt = CommandPrompt::new();
        prompt.set_input("o");
        let count = prompt.candidates().len();
        assert!(count > 1);
        assert_eq!(prompt.selected_index(), None);
        prompt.select_next();
        assert_eq!(prompt.selected_index(), Some(0));
        prompt.select_previous();
        assert_eq!(prompt.selected_index(), Some(count - 1));
        prompt.select_next();
        assert_eq!(prompt.selected_index(), Some(0));
    }

    #[test]
    fn nothing_is_highlighted_until_navigation() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        assert_eq!(prompt.selected_index(), None);
        prompt.set_input("o");
        assert_eq!(prompt.selected_index(), None);
        prompt.cycle_next();
        assert_eq!(prompt.selected_index(), Some(0));
        prompt.insert_char(' ');
        assert_eq!(prompt.selected_index(), None);
    }

    #[test]
    fn tab_cycle_substitutes_canonical_names() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.cycle_next();
        assert_eq!(prompt.input(), "open");
        prompt.cycle_next();
        assert_eq!(prompt.input(), "profile-save");
        prompt.cycle_previous();
        assert_eq!(prompt.input(), "open");
    }

    #[test]
    fn shift_tab_starts_at_last_candidate() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.cycle_previous();
        assert_eq!(prompt.input(), "quit");
    }

    #[test]
    fn tab_substitution_keeps_typed_arguments() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.set_input("he 42");
        prompt.cycle_next();
        assert_eq!(prompt.input(), "help 42");
    }

    #[test]
    fn typing_after_cycling_restarts_filtering() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.cycle_next();
        assert_eq!(prompt.input(), "open");
        prompt.insert_char(' ');
        assert_eq!(prompt.input(), "open ");
        assert_eq!(prompt.candidates().len(), 1);
        assert_eq!(prompt.candidates()[0].name, "open");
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
    fn history_recall_requests_the_caret_at_the_end() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.remember("open data.csv");
        prompt.remember("status");

        assert_eq!(prompt.history_previous(), Some("status"));
        assert!(prompt.take_caret_to_end());
        assert!(!prompt.take_caret_to_end());

        assert_eq!(prompt.history_previous(), Some("open data.csv"));
        assert!(prompt.take_caret_to_end());

        assert_eq!(prompt.history_next(), Some("status"));
        assert!(prompt.take_caret_to_end());

        // Clearing past the newest entry leaves an empty input, nothing to
        // place the caret after.
        assert_eq!(prompt.history_next(), None);
        assert!(!prompt.take_caret_to_end());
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
    fn backspace_never_removes_the_prefix_glyph() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.backspace();
        prompt.backspace();
        assert_eq!(prompt.input(), "");
        assert!(!prompt.input().contains(':'));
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
    fn insert_text_folds_newlines_and_resets_completion() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.set_input("o");
        prompt.cycle_next();
        assert_eq!(prompt.input(), "open");

        prompt.insert_text("ne\r\nline\nend");
        assert_eq!(prompt.input(), "openne line end");
        // The completion snapshot is gone, so the filter follows the new text.
        assert!(prompt.candidates().is_empty());
    }

    #[test]
    fn insert_text_resets_history_navigation() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.remember("status");
        assert_eq!(prompt.history_previous(), Some("status"));

        prompt.insert_text(" x");
        assert_eq!(prompt.input(), "status x");
        // History navigation was reset, so `history_next` no longer clears it.
        assert_eq!(prompt.history_next(), None);
        assert_eq!(prompt.input(), "status x");
    }

    #[test]
    fn insert_text_requires_active_prompt() {
        let mut prompt = CommandPrompt::new();
        prompt.insert_text("x");
        assert_eq!(prompt.input(), "");
    }

    #[test]
    fn highlighted_opens_on_exact_match_only_until_tab() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        assert!(prompt.highlighted().is_none());

        prompt.set_input("s");
        assert!(prompt.highlighted().is_none());

        prompt.set_input("save");
        assert!(prompt.highlighted().is_none());

        prompt.set_input("pin");
        assert_eq!(prompt.highlighted().map(|spec| spec.name), Some("pin"));

        prompt.set_input("info");
        assert_eq!(prompt.highlighted().map(|spec| spec.name), Some("status"));
    }

    #[test]
    fn tab_opens_details_and_text_edit_closes_them() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.cycle_next();
        assert!(prompt.highlighted().is_some());

        prompt.set_input("op");
        assert!(prompt.highlighted().is_none());
    }

    #[test]
    fn ghost_shows_the_untyped_canonical_suffix() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.set_input("op");
        assert_eq!(prompt.ghost(), Some("en"));

        prompt.set_input("vli");
        assert_eq!(prompt.ghost(), Some("ne"));

        // Alias prefixes do not spell the canonical name.
        prompt.set_input("ca");
        assert_eq!(prompt.ghost(), None);

        prompt.set_input("open");
        assert_eq!(prompt.ghost(), None);
        prompt.set_input("open ");
        assert_eq!(prompt.ghost(), None);
    }

    #[test]
    fn accepting_the_ghost_completes_the_verb() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.set_input("op");

        assert_eq!(prompt.accept_ghost(), Some("open"));
        assert_eq!(prompt.input(), "open");
        assert_eq!(prompt.selected_index(), None);
        assert_eq!(prompt.highlighted().map(|spec| spec.name), Some("open"));

        assert_eq!(prompt.accept_ghost(), None);
        assert_eq!(prompt.input(), "open");
    }

    #[test]
    fn tab_and_ghost_request_the_caret_at_the_end() {
        let mut prompt = CommandPrompt::new();
        prompt.activate();
        prompt.cycle_next();
        assert!(prompt.take_caret_to_end());
        assert!(!prompt.take_caret_to_end());

        prompt.set_input("op");
        assert_eq!(prompt.accept_ghost(), Some("open"));
        assert!(prompt.take_caret_to_end());

        prompt.cycle_next();
        prompt.insert_char(' ');
        assert!(!prompt.take_caret_to_end());
    }

    #[test]
    fn availability_follows_spec_metadata() {
        let mut core = CoreState::new();
        let profile_save = find("profile-save");
        assert!(profile_save.is_some());
        if let Some(spec) = profile_save {
            assert_eq!(availability(spec, &core), spec.unavailable_reason(&core));
            assert_eq!(availability(spec, &core), Some("No active profile"));
        }

        let clear = spec("clear-annotations");
        assert!(clear.is_some());
        if let Some(clear) = clear {
            assert_eq!(availability(clear, &core), Some("No annotations to clear"));
            assert_eq!(availability(clear, &core), clear.unavailable_reason(&core));
            core.create_view();
            assert!(core.execute("vline 1").is_ok());
            assert_eq!(availability(clear, &core), None);
        }

        let path = format!("{}/tests/fixtures/series.csv", env!("CARGO_MANIFEST_DIR"));
        assert!(core.execute(&format!("open {path} x=x y=y")).is_ok());
        if let Some(spec) = profile_save {
            assert_eq!(availability(spec, &core), None);
        }
    }

    #[test]
    fn removed_commands_are_not_in_catalog_or_offered() {
        for name in ["save", "load-session", "range-mode"] {
            assert!(find(name).is_none(), "{name} must not resolve");
            assert!(catalog().iter().all(|spec| spec.name != name));
            assert!(filter_candidates(name).iter().all(|spec| spec.name != name));
        }
        assert!(filter_candidates("load-session").is_empty());
        assert!(filter_candidates("range-mode").is_empty());
    }

    #[test]
    fn pin_status_table_are_in_catalog_and_filter() {
        for name in ["pin", "status", "table"] {
            assert!(spec(name).is_some(), "{name} missing from catalog");
            assert_eq!(
                filter_candidates(name).first().map(|spec| spec.name),
                Some(name)
            );
        }
    }
}
