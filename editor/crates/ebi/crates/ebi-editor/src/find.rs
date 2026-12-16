use crate::{Command, EditorBuffer, TextCore};
use ebi_core::text::Utf16Index;
use nori_input::{Key, KeyState, KeyboardEvent};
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

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindControl {
    ToggleReplace,
    Query,
    Replacement,
    Replace,
    ReplaceAll,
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
            ToggleReplace => ("Toggle replace", "›", Some(A::ToggleReplace)),
            Query => ("Find", "", None),
            Replacement => ("Replace", "", None),
            Replace => ("Replace", "Replace", Some(A::Replace { all: false })),
            ReplaceAll => ("Replace all", "Replace All", Some(A::Replace { all: true })),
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
            Self::ToggleReplace => Some(state.replace_visible),
            Self::CaseSensitive => Some(state.case_sensitive),
            Self::WholeWord => Some(state.whole_word),
            Self::Regex => Some(state.regex),
            _ => None,
        }
    }
    pub fn enabled(self, state: &FindState) -> bool {
        !matches!(
            self,
            Self::Previous | Self::Next | Self::Replace | Self::ReplaceAll
        ) || state.count != 0
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum FindAction {
    Key {
        #[serde(flatten, deserialize_with = "crate::web::deserialize_key")]
        input: KeyboardEvent,
        #[serde(default)]
        in_field: bool,
    },
    Open,
    OpenReplace,
    ToggleReplace,
    Replace {
        all: bool,
    },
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
pub struct FindState<'a> {
    pub visible: bool,
    pub replace_visible: bool,
    pub query: &'a str,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub current: Option<usize>,
    pub count: usize,
    pub invalid_pattern: bool,
    pub status: String,
}

impl FindState<'_> {
    pub fn short_status(&self) -> &str {
        if self.invalid_pattern {
            "Invalid"
        } else {
            &self.status
        }
    }
}

pub(super) struct Find {
    pub(super) visible: bool,
    pub(super) field: TextCore,
    pub(super) replacement: TextCore,
    pub(super) replace_visible: bool,
    pub(super) replace_focus: bool,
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
            replacement: TextCore::new(String::new(), true),
            replace_visible: false,
            replace_focus: false,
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

impl Find {
    fn query(&self) -> &str {
        &self.field.source
    }

    pub(super) fn active_match(&self) -> Option<Range<usize>> {
        self.active.map(|i| self.matches[i].clone())
    }

    fn compile(&mut self) {
        let query = self.query();
        self.pattern = (!query.is_empty()).then(|| {
            let pattern = if self.regex {
                query.to_owned()
            } else {
                regex::escape(query)
            };
            // Bound both sides during matching, allowing alternation to try a
            // longer branch if a shorter one ends midway through a word.
            let pattern = if self.whole_word {
                format!(r"\b{{start-half}}(?:{pattern})\b{{end-half}}")
            } else {
                pattern
            };
            RegexBuilder::new(&pattern)
                .case_insensitive(!self.case_sensitive)
                .multi_line(true)
                .crlf(true)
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
        self.matches
            .extend(pattern.find_iter(&core.source).map(|m| m.range()));
        self.active = self.selected(core);
    }

    fn selected(&self, core: &TextCore) -> Option<usize> {
        let selection = core.selection();
        self.matches
            .binary_search_by_key(&selection.start, |m| m.start)
            .ok()
            .filter(|&i| self.matches[i] == selection)
    }

    fn near(&self, offset: usize, backwards: bool) -> Option<usize> {
        let count = self.matches.len();
        (count != 0).then(|| {
            let index = self.matches.partition_point(|item| item.start < offset);
            if backwards {
                index.checked_sub(1).unwrap_or(count - 1)
            } else {
                index % count
            }
        })
    }

    // Translate editor escapes once per operation. Use braced numeric
    // capture names so "$1px" means the first capture followed by "px".
    fn replacement_pattern(&self, pattern: &Regex) -> String {
        let mut chars = self.replacement.source.chars();
        let mut out = String::new();
        while let Some(c) = chars.next() {
            let rest = chars.as_str();
            match (c, rest.chars().next()) {
                ('\\', Some(escape @ ('n' | 'r' | 't' | '\\'))) => {
                    chars.next();
                    out.push(match escape {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        _ => '\\',
                    });
                }
                ('$', Some('&' | '$')) => {
                    out.push_str(if chars.next() == Some('&') {
                        "${0}"
                    } else {
                        "$$"
                    });
                }
                ('$', next) => {
                    let (key, len) = if let Some((name, _)) =
                        rest.strip_prefix('{').and_then(|s| s.split_once('}'))
                    {
                        (name, name.len() + 2)
                    } else {
                        let numeric = next.is_some_and(|c| c.is_ascii_digit());
                        let end = rest
                            .find(|c: char| {
                                if numeric {
                                    !c.is_ascii_digit()
                                } else {
                                    !c.is_ascii_alphanumeric() && c != '_'
                                }
                            })
                            .unwrap_or(rest.len());
                        (&rest[..end], end)
                    };
                    if key
                        .parse::<usize>()
                        .is_ok_and(|i| i < pattern.captures_len())
                        || pattern.capture_names().flatten().any(|name| name == key)
                    {
                        out.push_str("${");
                        out.push_str(key);
                        out.push('}');
                        chars = rest[len..].chars();
                    } else {
                        // An unknown capture (e.g. a JS identifier like
                        // $value) would be silently deleted by expand().
                        out.push_str("$$");
                    }
                }
                _ => out.push(c),
            }
        }
        out
    }

    fn key(&self, input: KeyboardEvent, in_field: bool) -> Option<FindAction> {
        if input.state != KeyState::Pressed {
            return None;
        }
        let m = input.modifiers;
        let primary = m.primary() || m.meta;
        if !m.shift
            && ((m.meta && m.alt && matches!(input.key, Key::Character('f' | 'F')))
                || (!m.meta
                    && !m.alt
                    && m.primary()
                    && matches!(input.key, Key::Character('h' | 'H'))))
        {
            return Some(FindAction::OpenReplace);
        }
        if in_field && self.replace_visible && input.key == Key::Enter {
            if m.alt && primary {
                return Some(FindAction::Replace { all: true });
            }
            if self.replace_focus && !m.alt && !primary {
                return Some(FindAction::Replace { all: false });
            }
        }
        if in_field && m.alt && !m.shift && !m.ctrl {
            let option = match input.key {
                Key::Character('c' | 'C') => FindOption::CaseSensitive,
                Key::Character('w' | 'W') => FindOption::WholeWord,
                Key::Character('r' | 'R') => FindOption::Regex,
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
            match input.key {
                Key::Escape => Some(Command::Dismiss),
                Key::Enter => Some(Command::Newline),
                _ => None,
            }
        })?;
        FindAction::for_command(command, self.visible, in_field, m.shift)
    }
}

pub(super) fn shortcut(input: KeyboardEvent) -> Option<Command> {
    let m = input.modifiers;
    let primary = m.primary() || m.meta;
    if input.state != KeyState::Pressed || m.alt {
        return None;
    }
    if primary && !m.shift && matches!(input.key, Key::Character('f' | 'F')) {
        Some(Command::Find)
    } else if (!primary && input.key == Key::Function(3))
        || (m.meta && matches!(input.key, Key::Character('g' | 'G')))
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
    pub fn find_visible(&self) -> bool {
        self.find.visible
    }

    #[cfg(feature = "surface")]
    pub(crate) fn find_field(&self) -> &TextCore {
        if self.find.replace_focus {
            &self.find.replacement
        } else {
            &self.find.field
        }
    }

    #[cfg(feature = "surface")]
    pub(crate) fn edit_find_field<T>(&mut self, edit: impl FnOnce(&mut TextCore) -> T) -> T {
        if self.find.replace_focus {
            return edit(&mut self.find.replacement);
        }
        let rev = self.find.field.revision;
        let result = edit(&mut self.find.field);
        if self.find.field.revision != rev && self.find.visible {
            self.update_find(self.core.selection().start);
        }
        result
    }

    pub fn find_state(&self) -> FindState<'_> {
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
            replace_visible: find.replace_visible,
            query: find.query(),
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
    ) -> impl Iterator<Item = (Range<usize>, bool)> + Clone + '_ {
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
        let in_field = matches!(action, Key { in_field: true, .. });
        let action = match action {
            Key { input, in_field } => self.find.key(input, in_field)?,
            Activate { control } => control.action()?,
            action => action,
        };
        Some(match action {
            ToggleReplace => {
                if !self.find.visible {
                    return None;
                }
                self.find.replace_visible = !self.find.replace_visible;
                self.find.replace_focus = false;
                FindFocus::Query
            }
            Open | OpenReplace => {
                self.commit_composition();
                self.dismiss_completion();
                self.external.snippet = Default::default();
                self.find.replace_visible = matches!(action, OpenReplace);
                self.find.replace_focus = false;
                let selection = self.core.selection();
                let mut start = selection.start;
                // Refocusing a result must preserve the original pattern, not
                // replace it with the literal text of the most recent match.
                let previous = if self.find.visible {
                    self.find.active_match()
                } else {
                    self.find.last_match.take()
                };
                if !in_field && previous.as_ref() != Some(&selection) {
                    let seed = if selection.is_empty() {
                        self.caret_word()
                    } else {
                        selection.clone()
                    };
                    let text = &self.source()[seed.clone()];
                    if !text.contains(['\r', '\n'])
                        && (!selection.is_empty() || text.starts_with(crate::is_word_char))
                    {
                        let query = if self.find.regex {
                            regex::escape(text)
                        } else {
                            text.to_owned()
                        };
                        self.find.field.synchronize(query);
                        start = seed.start;
                    }
                }
                self.find.visible = true;
                self.update_find(start);
                FindFocus::Query
            }
            Close => {
                if !self.find.visible {
                    return None;
                }
                self.find.visible = false;
                self.find.replace_visible = false;
                self.find.replace_focus = false;
                self.find.last_match = self.find.active_match();
                self.find.matches.clear();
                self.find.active = None;
                FindFocus::Editor
            }
            Query { query } => {
                self.find.field.synchronize(query);
                self.update_find(self.core.selection().start);
                FindFocus::Unchanged
            }
            Toggle { option } => {
                let flag = match option {
                    FindOption::CaseSensitive => &mut self.find.case_sensitive,
                    FindOption::WholeWord => &mut self.find.whole_word,
                    FindOption::Regex => &mut self.find.regex,
                };
                *flag = !*flag;
                self.update_find(self.core.selection().start);
                FindFocus::Unchanged
            }
            Replace { all } => {
                if !self.find.replace_visible {
                    return None;
                }
                self.replace_matches(all);
                FindFocus::Unchanged
            }
            Next | Previous => {
                let backwards = matches!(action, Previous);
                if !self.find.visible {
                    if self.find.query().is_empty() {
                        return self.find_action(Open);
                    }
                    self.find.visible = true;
                    self.find.refresh(&self.core);
                }
                // Search strictly after a selected result (including an empty
                // regex match). Positions are compared, never used to slice.
                let skip = !backwards && self.find.selected(&self.core).is_some();
                let offset = self.core.selection().start + usize::from(skip);
                self.select_find(self.find.near(offset, backwards));
                FindFocus::Unchanged
            }
            Key { .. } | Activate { .. } => unreachable!(),
        })
    }

    #[cfg(feature = "surface")]
    pub(super) fn select_find_matches(&mut self) {
        if self.find.matches.is_empty() {
            return;
        }
        let active = self.find.active.unwrap_or(0);
        self.unfold_where(|_| false);
        self.select_find(Some(active));
        let matches = self
            .find
            .matches
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != active)
            .map(|(_, r)| crate::cursors::Selection {
                anchor: r.start,
                caret: r.end,
            })
            .chain([self.core.primary()])
            .collect();
        self.select_many(matches);
    }

    fn replace_matches(&mut self, all: bool) {
        let find = &self.find;
        let Some(Ok(pattern)) = &find.pattern else {
            return;
        };
        if find.matches.is_empty() {
            return;
        }
        let replacement = if find.regex {
            find.replacement_pattern(pattern)
        } else {
            find.replacement.source.clone()
        };
        let expand = find.regex && replacement.contains('$');
        let replace = |r: &Range<usize>| {
            if !expand {
                return replacement.clone();
            }
            let mut result = String::new();
            pattern
                .captures_at(self.source(), r.start)
                .expect("cached match")
                .expand(&replacement, &mut result);
            result
        };
        if all {
            let edits = find
                .matches
                .iter()
                .map(|r| (r.clone(), replace(r)))
                .collect();
            self.apply_edits(edits).expect("disjoint find matches");
        } else if let Some(index) = find.selected(&self.core) {
            let range = find.matches[index].clone();
            let text = replace(&range);
            let next = range.start + text.len() + usize::from(range.is_empty());
            self.commit_replace(range, &text);
            self.select_find(self.find.near(next, false));
        } else {
            // After moving the caret, reveal the target before replacing it.
            self.select_find(find.near(self.core.selection().start, false));
        }
    }

    fn update_find(&mut self, start: usize) {
        self.find.compile();
        self.find.refresh(&self.core);
        self.select_find(self.find.active.or_else(|| self.find.near(start, false)));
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
