use crate::{EditorBuffer, KeyInput, Text};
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
    Query { query: String },
    Toggle { option: FindOption },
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
    pub query: &'a str,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub current: Option<usize>,
    pub count: usize,
    pub invalid_pattern: bool,
    pub status: String,
}

#[derive(Serialize)]
pub struct FindUpdate<'a> {
    #[serde(flatten)]
    pub state: FindState<'a>,
    pub focus: FindFocus,
}

#[derive(Default)]
pub(super) struct Find {
    visible: bool,
    query: String,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    pattern: Option<Result<Regex, regex::Error>>,
    matches: Vec<Match>,
    active: Option<usize>,
}

struct Match {
    bytes: Range<usize>,
    utf16: Range<usize>,
}

impl Find {
    fn compile(&mut self) {
        self.pattern = (!self.query.is_empty()).then(|| {
            let pattern = if self.regex {
                self.query.clone()
            } else {
                regex::escape(&self.query)
            };
            RegexBuilder::new(&pattern)
                .case_insensitive(!self.case_sensitive)
                .multi_line(true)
                .build()
        });
    }

    pub(super) fn refresh(&mut self, text: &Text) {
        self.matches.clear();
        self.active = None;
        let Some(Ok(pattern)) = &self.pattern else {
            return;
        };
        if !self.visible {
            return;
        }
        let mut byte = 0;
        let mut utf16 = 0;
        for found in pattern.find_iter(&text.source) {
            let bytes = found.range();
            if self.whole_word
                && (text.source[..bytes.start].chars().next_back().is_some_and(word)
                    || text.source[bytes.end..].chars().next().is_some_and(word))
            {
                continue;
            }
            let start = utf16 + text.source[byte..bytes.start].encode_utf16().count();
            utf16 = start + found.as_str().encode_utf16().count();
            byte = bytes.end;
            self.matches.push(Match { bytes, utf16: start..utf16 });
        }
        let selection = text.selection();
        self.active = self.matches.iter().position(|item| item.bytes == selection);
    }

    fn near(&self, offset: usize, backwards: bool) -> Option<usize> {
        let count = self.matches.len();
        if count == 0 {
            return None;
        }
        let index = self.matches.partition_point(|item| item.bytes.start < offset);
        Some(if backwards {
            index.checked_sub(1).unwrap_or(count - 1)
        } else {
            index % count
        })
    }

    fn key(&self, input: KeyInput, in_field: bool) -> Option<FindAction> {
        use FindAction::*;
        let modifiers = input.modifiers;
        let primary = modifiers.control || modifiers.meta;
        if modifiers.alt {
            return None;
        }
        if primary && !modifiers.shift && input.key.eq_ignore_ascii_case("f") {
            return Some(Open);
        }
        if primary {
            return None;
        }
        match input.key.as_str() {
            "Escape" if self.visible => Some(Close),
            "Enter" if !in_field => None,
            "Enter" | "F3" if modifiers.shift => Some(Previous),
            "Enter" | "F3" => Some(Next),
            _ => None,
        }
    }
}

fn word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

impl EditorBuffer {
    pub fn find_state(&self) -> FindState<'_> {
        let find = &self.find;
        let current = find.active.map(|index| index + 1);
        let count = find.matches.len();
        let invalid_pattern = find.pattern.as_ref().is_some_and(Result::is_err);
        let status = if invalid_pattern {
            "Invalid regular expression".into()
        } else if count != 0 {
            format!("{} of {count}", current.unwrap_or(0))
        } else if !find.query.is_empty() {
            "No results".into()
        } else {
            String::new()
        };
        FindState {
            visible: find.visible,
            query: &find.query,
            case_sensitive: find.case_sensitive,
            whole_word: find.whole_word,
            regex: find.regex,
            current,
            count,
            invalid_pattern,
            status,
        }
    }

    pub fn find_marks(&self, visible: Range<usize>) -> impl Iterator<Item = (Range<usize>, bool)> + '_ {
        let first = self.find.matches.partition_point(|item| item.utf16.end < visible.start);
        self.find.matches[first..].iter().enumerate()
            .take_while(move |(_, item)| item.utf16.start <= visible.end)
            .map(move |(index, item)| (item.utf16.clone(), self.find.active == Some(first + index)))
    }

    pub fn find_action(&mut self, action: FindAction) -> Option<FindFocus> {
        use FindAction::*;
        let action = if let Key { input, in_field } = action {
            self.find.key(input, in_field)?
        } else {
            action
        };
        let focus = match action {
            Open => {
                self.commit_composition();
                let selected = self.selected_text();
                if !self.find.visible {
                    if !selected.is_empty() && !selected.contains(['\r', '\n']) {
                        self.find.query = if self.find.regex {
                            regex::escape(selected)
                        } else {
                            selected.to_owned()
                        };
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
                self.find.matches.clear();
                self.find.active = None;
                FindFocus::Editor
            }
            Query { query } => {
                self.find.query = query;
                self.update_find(false);
                FindFocus::Unchanged
            }
            Toggle { option } => {
                let value = match option {
                    FindOption::CaseSensitive => &mut self.find.case_sensitive,
                    FindOption::WholeWord => &mut self.find.whole_word,
                    FindOption::Regex => &mut self.find.regex,
                };
                *value = !*value;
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
                let current = self.find.active.filter(|&index| self.find.matches[index].bytes == self.text.selection());
                let count = self.find.matches.len();
                let index = current.map_or_else(
                    || self.find.near(self.text.selection().start, backwards),
                    |index| Some(if backwards { index.checked_sub(1).unwrap_or(count - 1) } else { (index + 1) % count }),
                );
                self.select_find(index);
                FindFocus::Unchanged
            }
            Key { .. } => unreachable!(),
        };
        Some(focus)
    }

    fn update_find(&mut self, backwards: bool) {
        self.find.compile();
        self.find.refresh(&self.text);
        self.select_find(self.find.active.or_else(|| self.find.near(self.text.selection().start, backwards)));
    }

    fn select_find(&mut self, index: Option<usize>) {
        self.find.active = index;
        if let Some(index) = index {
            let range = self.find.matches[index].bytes.clone();
            let count = self.folds.len();
            self.folds.retain(|fold| range.end <= fold.start || range.start >= fold.end);
            if count != self.folds.len() {
                self.display = None;
                self.revision += 1;
            }
            self.text.anchor = range.start;
            self.set_caret(range.end, true);
        }
    }
}
