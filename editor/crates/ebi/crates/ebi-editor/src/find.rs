use crate::{Command, EditorBuffer, KeyInput, TextCore};
use ebi_core::text::Utf16Index;
use ebi_lang::editing::is_ident_char;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindOption {
    CaseSensitive,
    WholeWord,
    Regex,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindControl {
    Query,
    Status,
    CaseSensitive,
    WholeWord,
    Regex,
    Previous,
    Next,
    Close,
}

impl FindControl {
    fn spec(self) -> (&'static str, &'static str, Option<FindAction>) {
        use {FindAction as A, FindControl::*, FindOption as O};
        let t = |option| Some(A::Toggle { option });
        match self {
            Query => ("Find", "", None),
            Status => ("", "", None),
            CaseSensitive => ("Match case", "Aa", t(O::CaseSensitive)),
            WholeWord => ("Match whole word", "Ab", t(O::WholeWord)),
            Regex => ("Use regular expression", ".*", t(O::Regex)),
            Previous => ("Previous match", "↑", Some(A::Previous)),
            Next => ("Next match", "↓", Some(A::Next)),
            Close => ("Close find", "×", Some(A::Close)),
        }
    }

    pub fn label(self) -> &'static str {
        self.spec().0
    }
    pub fn symbol(self) -> &'static str {
        self.spec().1
    }
    pub fn action(self) -> Option<FindAction> {
        self.spec().2
    }
    pub fn pressed(self, state: &FindState) -> Option<bool> {
        match self {
            Self::CaseSensitive => Some(state.case_sensitive),
            Self::WholeWord => Some(state.whole_word),
            Self::Regex => Some(state.regex),
            _ => None,
        }
    }
    pub fn enabled(self, state: &FindState) -> bool {
        !matches!(self, Self::Previous | Self::Next) || state.count != 0
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum FindAction {
    Key {
        #[serde(flatten)]
        input: KeyInput,
        #[serde(default)]
        in_field: bool,
    },
    Open,
    Close,
    Next,
    Previous,
    Query {
        query: String,
    },
    Toggle {
        option: FindOption,
    },
    Activate {
        control: FindControl,
    },
}

impl FindAction {
    pub(super) fn for_command(
        command: Command,
        visible: bool,
        in_field: bool,
        reverse: bool,
    ) -> Option<Self> {
        match command {
            Command::Find => Some(Self::Open),
            Command::FindNext => Some(Self::Next),
            Command::FindPrevious => Some(Self::Previous),
            Command::Dismiss if visible => Some(Self::Close),
            Command::Newline if in_field => Some(if reverse { Self::Previous } else { Self::Next }),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindFocus {
    Unchanged,
    Query,
    Editor,
}

#[derive(Serialize)]
pub struct FindState {
    pub visible: bool,
    pub query: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub current: Option<usize>,
    pub count: usize,
    pub invalid_pattern: bool,
    pub status: String,
}

pub(super) struct Find {
    pub(super) visible: bool,
    pub(super) field: TextCore,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    pattern: Option<Result<Regex, regex::Error>>,
    matches: Vec<Range<usize>>,
    active: Option<usize>,
    last_match: Option<Range<usize>>,
}

impl Default for Find {
    fn default() -> Self {
        Self {
            visible: false,
            field: TextCore::new(String::new(), true),
            case_sensitive: false,
            whole_word: false,
            regex: false,
            pattern: None,
            matches: Vec::new(),
            active: None,
            last_match: None,
        }
    }
}

pub(crate) fn is_escape(key: &str) -> bool {
    matches!(key, "Escape" | "Esc" | "\u{1b}")
}

fn step_index(index: usize, count: usize, backwards: bool, advance_forward: bool) -> usize {
    if backwards {
        index.checked_sub(1).unwrap_or(count - 1)
    } else {
        (index + usize::from(advance_forward)) % count
    }
}

impl Find {
    fn query(&self) -> &str {
        &self.field.source
    }

    fn compile(&mut self) {
        let query = self.query();
        self.pattern = (!query.is_empty()).then(|| {
            let pattern = if self.regex {
                query.to_owned()
            } else {
                regex::escape(query)
            };
            RegexBuilder::new(&pattern)
                .case_insensitive(!self.case_sensitive)
                .multi_line(true)
                .build()
        });
    }

    pub(super) fn refresh(&mut self, core: &TextCore) {
        self.matches.clear();
        self.active = None;
        let Some(Ok(pattern)) = &self.pattern else {
            return;
        };
        if !self.visible {
            self.last_match = None;
            return;
        }
        for found in pattern.find_iter(&core.source) {
            let bytes = found.range();
            if self.whole_word
                && (core.source[..bytes.start]
                    .chars()
                    .next_back()
                    .is_some_and(is_ident_char)
                    || core.source[bytes.end..]
                        .chars()
                        .next()
                        .is_some_and(is_ident_char))
            {
                continue;
            }
            self.matches.push(bytes);
        }
        let selection = core.selection();
        self.active = self.matches.iter().position(|item| *item == selection);
    }

    fn near(&self, offset: usize, backwards: bool) -> Option<usize> {
        let count = self.matches.len();
        (count != 0).then(|| {
            step_index(
                self.matches.partition_point(|item| item.start < offset),
                count,
                backwards,
                false,
            )
        })
    }

    fn key(&self, input: &KeyInput, in_field: bool) -> Option<FindAction> {
        let m = input.modifiers;
        let primary = m.control || m.meta;
        if in_field && m.alt && !primary {
            let option = match input.key.to_ascii_lowercase().as_str() {
                "c" => FindOption::CaseSensitive,
                "w" => FindOption::WholeWord,
                "r" => FindOption::Regex,
                _ => return None,
            };
            return Some(FindAction::Toggle { option });
        }
        if m.alt {
            return None;
        }
        let command = shortcut(input).or_else(|| {
            if primary {
                return None;
            }
            match input.key.as_str() {
                k if is_escape(k) => Some(Command::Dismiss),
                "Enter" | "Return" | "\r" | "\n" => Some(Command::Newline),
                _ => None,
            }
        })?;
        FindAction::for_command(command, self.visible, in_field, m.shift)
    }
}

pub(super) fn shortcut(input: &KeyInput) -> Option<Command> {
    let m = input.modifiers;
    let primary = m.control || m.meta;
    if m.alt {
        return None;
    }
    if primary && !m.shift && input.key.eq_ignore_ascii_case("f") {
        Some(Command::Find)
    } else if (!primary && matches!(input.key.as_str(), "F3" | "\u{f706}"))
        || (m.meta && input.key.eq_ignore_ascii_case("g"))
    {
        Some(if m.shift {
            Command::FindPrevious
        } else {
            Command::FindNext
        })
    } else {
        None
    }
}

impl EditorBuffer {
    pub const FIND_PANEL_HEIGHT: f64 = 32.;
    pub fn find_visible(&self) -> bool {
        self.find.visible
    }

    #[cfg(feature = "surface")]
    pub(crate) fn find_field(&self) -> &TextCore {
        &self.find.field
    }

    #[cfg(feature = "surface")]
    pub(crate) fn edit_find_field<T>(&mut self, edit: impl FnOnce(&mut TextCore) -> T) -> T {
        let rev = self.find.field.revision;
        let result = edit(&mut self.find.field);
        if self.find.field.revision != rev && self.find.visible {
            self.update_find(false);
        }
        result
    }

    pub(crate) fn find_panel_layout(&self, width: f64) -> Option<[(FindControl, [f64; 4]); 8]> {
        use FindControl::*;
        if !width.is_finite() || width <= 0. {
            return None;
        }
        const PAD: f64 = 4.;
        const GAP: f64 = 3.;
        const ITEM_H: f64 = 24.;
        let controls = [
            Query,
            CaseSensitive,
            WholeWord,
            Regex,
            Status,
            Previous,
            Next,
            Close,
        ];
        let button = (width / 12.).clamp(15., 26.);
        let invalid = self.find.pattern.as_ref().is_some_and(Result::is_err);
        let status = if invalid {
            (width / 3.).clamp(28., 160.)
        } else {
            (width / 5.).clamp(28., 82.)
        };
        let mut widths = [42., button, button, button, status, button, button, button];
        let inner = (width - 2. * PAD - GAP * (controls.len() - 1) as f64).max(0.);
        let total: f64 = widths.iter().sum();
        if inner >= total {
            widths[0] += inner - total;
        } else if total > 0. {
            let scale = inner / total;
            for w in &mut widths {
                *w *= scale;
            }
        }
        let (mut x, y) = (PAD, (Self::FIND_PANEL_HEIGHT - ITEM_H) / 2.);
        Some(std::array::from_fn(|i| {
            let bounds = [x, y, widths[i], ITEM_H];
            x += widths[i] + GAP;
            (controls[i], bounds)
        }))
    }

    pub fn find_panel(&self, width: f64) -> Vec<(FindControl, [f64; 4])> {
        self.find_panel_layout(width)
            .map_or_else(Vec::new, Vec::from)
    }

    pub fn find_state(&self) -> FindState {
        let find = &self.find;
        let (current, count) = (find.active.map(|i| i + 1), find.matches.len());
        let invalid_pattern = find.pattern.as_ref().is_some_and(Result::is_err);
        let status = if invalid_pattern {
            "Invalid regular expression".into()
        } else if count != 0 {
            format!("{} of {count}", current.unwrap_or(0))
        } else if !find.query().is_empty() {
            "No results".into()
        } else {
            String::new()
        };
        FindState {
            visible: find.visible,
            query: find.query().to_owned(),
            case_sensitive: find.case_sensitive,
            whole_word: find.whole_word,
            regex: find.regex,
            current,
            count,
            invalid_pattern,
            status,
        }
    }

    pub(crate) fn find_marks_bytes(
        &self,
        visible: Range<usize>,
    ) -> impl Iterator<Item = (Range<usize>, bool)> + '_ {
        let first = self.find.matches.partition_point(|m| m.end < visible.start);
        self.find.matches[first..]
            .iter()
            .enumerate()
            .take_while(move |(_, m)| m.start <= visible.end)
            .filter(|(_, m)| {
                !self
                    .folds
                    .iter()
                    .any(|f| f.contains(&m.start) && m.end <= f.end)
            })
            .map(move |(i, m)| (m.clone(), self.find.active == Some(first + i)))
    }

    pub fn find_marks(
        &self,
        visible: Range<usize>,
    ) -> impl Iterator<Item = (Range<usize>, bool)> + '_ {
        let utf16 = if self.find.matches.is_empty() {
            Utf16Index::default()
        } else {
            Utf16Index::new(self.source())
        };
        let bytes = utf16.byte_at_utf16(self.source(), visible.start)
            ..utf16.byte_at_utf16(self.source(), visible.end);
        self.find_marks_bytes(bytes).map(move |(r, active)| {
            (
                utf16.utf16_at_byte(r.start)..utf16.utf16_at_byte(r.end),
                active,
            )
        })
    }

    pub fn find_action(&mut self, action: FindAction) -> Option<FindFocus> {
        use FindAction::*;
        let action = match action {
            Key { input, in_field } => self.find.key(&input, in_field)?,
            Activate { control } => control.action()?,
            action => action,
        };
        Some(match action {
            Open => {
                self.commit_composition();
                let selected = self.selected_text();
                if !self.find.visible {
                    if !selected.is_empty()
                        && !selected.contains(['\r', '\n'])
                        && self.find.last_match.as_ref() != Some(&self.core.selection())
                    {
                        let query = if self.find.regex {
                            regex::escape(selected)
                        } else {
                            selected.to_owned()
                        };
                        self.find.field.synchronize(query);
                    }
                    self.find.visible = true;
                    self.update_find(false);
                }
                self.completion = None;
                FindFocus::Query
            }
            Close => {
                if !self.find.visible {
                    return None;
                }
                self.find.visible = false;
                self.find.last_match = self.find.active.map(|i| self.find.matches[i].clone());
                self.find.matches.clear();
                self.find.active = None;
                FindFocus::Editor
            }
            Query { query } => {
                self.find.field.synchronize(query);
                self.update_find(false);
                FindFocus::Unchanged
            }
            Toggle { option } => {
                let flag = match option {
                    FindOption::CaseSensitive => &mut self.find.case_sensitive,
                    FindOption::WholeWord => &mut self.find.whole_word,
                    FindOption::Regex => &mut self.find.regex,
                };
                *flag = !*flag;
                self.update_find(false);
                FindFocus::Unchanged
            }
            Next | Previous => {
                let backwards = matches!(action, Previous);
                if !self.find.visible {
                    self.find.visible = true;
                    self.update_find(backwards);
                    return Some(FindFocus::Query);
                }
                let current = self
                    .find
                    .active
                    .filter(|&i| self.find.matches[i] == self.core.selection());
                let count = self.find.matches.len();
                let index = current.map_or_else(
                    || self.find.near(self.core.selection().start, backwards),
                    |i| Some(step_index(i, count, backwards, true)),
                );
                self.select_find(index);
                FindFocus::Unchanged
            }
            Key { .. } | Activate { .. } => unreachable!(),
        })
    }

    fn update_find(&mut self, backwards: bool) {
        self.find.compile();
        self.find.refresh(&self.core);
        self.select_find(
            self.find
                .active
                .or_else(|| self.find.near(self.core.selection().start, backwards)),
        );
    }

    fn select_find(&mut self, index: Option<usize>) {
        self.find.active = index;
        if let Some(index) = index {
            let range = self.find.matches[index].clone();
            self.unfold_where(|f| {
                range.start >= f.end || range.end <= f.start && !f.contains(&range.start)
            });
            self.select_bytes(range.start, range.end);
        }
    }
}
