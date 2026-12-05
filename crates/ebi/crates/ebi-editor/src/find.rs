use crate::{Command, EditorBuffer, KeyInput, Text};
use ika::layout::flow::{Align, Child, Direction, Flow, Justify};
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
    pub fn label(self) -> &'static str {
        match self {
            Self::Query => "Find",
            Self::Status => "",
            Self::CaseSensitive => "Match case",
            Self::WholeWord => "Match whole word",
            Self::Regex => "Use regular expression",
            Self::Previous => "Previous match",
            Self::Next => "Next match",
            Self::Close => "Close find",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::CaseSensitive => "Aa",
            Self::WholeWord => "Ab",
            Self::Regex => ".*",
            Self::Previous => "↑",
            Self::Next => "↓",
            Self::Close => "×",
            _ => "",
        }
    }

    pub fn action(self) -> Option<FindAction> {
        use FindControl::*;
        Some(match self {
            Query | Status => return None,
            CaseSensitive => FindAction::Toggle {
                option: FindOption::CaseSensitive,
            },
            WholeWord => FindAction::Toggle {
                option: FindOption::WholeWord,
            },
            Regex => FindAction::Toggle {
                option: FindOption::Regex,
            },
            Previous => FindAction::Previous,
            Next => FindAction::Next,
            Close => FindAction::Close,
        })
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
    pub(super) fn from_command(command: Command) -> Option<Self> {
        match command {
            Command::Find => Some(Self::Open),
            Command::FindNext => Some(Self::Next),
            Command::FindPrevious => Some(Self::Previous),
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

#[derive(Default)]
pub(super) struct Find {
    visible: bool,
    field: Option<Box<EditorBuffer>>,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    pattern: Option<Result<Regex, regex::Error>>,
    matches: Vec<Match>,
    active: Option<usize>,
    last_match: Option<Range<usize>>,
}

struct Match {
    bytes: Range<usize>,
    utf16: Range<usize>,
}

impl Find {
    fn field(&mut self) -> &mut EditorBuffer {
        self.field.get_or_insert_with(|| {
            Box::new(EditorBuffer {
                plain: true,
                ..EditorBuffer::new(String::new(), Vec::new())
            })
        })
    }

    fn query(&self) -> &str {
        self.field.as_deref().map_or("", EditorBuffer::source)
    }

    fn set_query(&mut self, query: String) {
        self.field().synchronize(query);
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

    pub(super) fn refresh(&mut self, text: &Text) {
        self.matches.clear();
        self.active = None;
        let Some(Ok(pattern)) = &self.pattern else {
            return;
        };
        if !self.visible {
            self.last_match = None;
            return;
        }
        let mut byte = 0;
        let mut utf16 = 0;
        for found in pattern.find_iter(&text.source) {
            let bytes = found.range();
            if self.whole_word
                && (text.source[..bytes.start]
                    .chars()
                    .next_back()
                    .is_some_and(word)
                    || text.source[bytes.end..].chars().next().is_some_and(word))
            {
                continue;
            }
            let start = utf16 + text.source[byte..bytes.start].encode_utf16().count();
            utf16 = start + found.as_str().encode_utf16().count();
            byte = bytes.end;
            self.matches.push(Match {
                bytes,
                utf16: start..utf16,
            });
        }
        let selection = text.selection();
        self.active = self.matches.iter().position(|item| item.bytes == selection);
    }

    fn near(&self, offset: usize, backwards: bool) -> Option<usize> {
        let count = self.matches.len();
        if count == 0 {
            return None;
        }
        let index = self
            .matches
            .partition_point(|item| item.bytes.start < offset);
        Some(if backwards {
            index.checked_sub(1).unwrap_or(count - 1)
        } else {
            index % count
        })
    }

    fn key(&self, input: &KeyInput, in_field: bool) -> Option<FindAction> {
        use FindAction::*;
        let modifiers = input.modifiers;
        let primary = modifiers.control || modifiers.meta;
        if in_field && modifiers.alt && !primary {
            let option = match input.key.to_ascii_lowercase().as_str() {
                "c" => FindOption::CaseSensitive,
                "w" => FindOption::WholeWord,
                "r" => FindOption::Regex,
                _ => return None,
            };
            return Some(Toggle { option });
        }
        if modifiers.alt {
            return None;
        }
        if let Some(action) = shortcut(input).and_then(FindAction::from_command) {
            return Some(action);
        }
        if primary {
            return None;
        }
        match input.key.as_str() {
            "Escape" | "Esc" | "\u{1b}" if self.visible => Some(Close),
            "Enter" | "Return" | "\r" | "\n" if in_field => {
                Some(if modifiers.shift { Previous } else { Next })
            }
            _ => None,
        }
    }
}

pub(super) fn shortcut(input: &KeyInput) -> Option<Command> {
    let modifiers = input.modifiers;
    let primary = modifiers.control || modifiers.meta;
    if modifiers.alt {
        return None;
    }
    if primary && !modifiers.shift && input.key.eq_ignore_ascii_case("f") {
        Some(Command::Find)
    } else if (!primary && matches!(input.key.as_str(), "F3" | "\u{f706}"))
        || (modifiers.meta && input.key.eq_ignore_ascii_case("g"))
    {
        Some(if modifiers.shift {
            Command::FindPrevious
        } else {
            Command::FindNext
        })
    } else {
        None
    }
}

fn word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

impl EditorBuffer {
    pub fn find_visible(&self) -> bool {
        self.find.visible
    }

    pub fn find_input(&self) -> Option<&EditorBuffer> {
        self.find.field.as_deref()
    }

    pub fn edit_find_input<T>(&mut self, edit: impl FnOnce(&mut EditorBuffer) -> T) -> T {
        let field = self.find.field();
        let revision = field.revision();
        let result = edit(field);
        if field.revision() != revision && self.find.visible {
            self.update_find(false);
        }
        result
    }

    pub fn find_panel(&self, width: f64) -> Vec<(FindControl, [f64; 4])> {
        use FindControl::*;
        if !width.is_finite() || width <= 0. {
            return Vec::new();
        }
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
        let mut sizes = controls.map(|control| Child {
            size: [
                match control {
                    Query => 42.,
                    Status if invalid => (width / 3.).clamp(28., 160.),
                    Status => (width / 5.).clamp(28., 82.),
                    _ => button,
                },
                24.,
            ],
            grow: if matches!(control, Query) { 1. } else { 0. },
            shrink: 1.,
            basis: None,
            absolute: false,
        });
        let plan = Flow {
            width,
            fit: false,
            height: Some(Self::FIND_PANEL_HEIGHT),
            gap: 3.,
            padding: 4.,
            direction: Direction::Row,
            align: Align::Center,
            justify: Justify::Start,
            wrap: false,
        }
        .resolve(&mut sizes, None)
        .expect("editor find bar layout");
        controls
            .into_iter()
            .zip(plan.items.iter())
            .map(|(control, item)| {
                let [x, y] = item.position;
                let [w, h] = item.size;
                (control, [x, y, w, h])
            })
            .collect()
    }

    pub const FIND_PANEL_HEIGHT: f64 = 32.;

    pub fn find_state(&self) -> FindState {
        let find = &self.find;
        let current = find.active.map(|index| index + 1);
        let count = find.matches.len();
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

    pub fn find_marks(
        &self,
        visible: Range<usize>,
    ) -> impl Iterator<Item = (Range<usize>, bool)> + '_ {
        let first = self
            .find
            .matches
            .partition_point(|item| item.utf16.end < visible.start);
        self.find.matches[first..]
            .iter()
            .enumerate()
            .take_while(move |(_, item)| item.utf16.start <= visible.end)
            .filter(|(_, item)| {
                !self
                    .folds
                    .iter()
                    .any(|fold| fold.contains(&item.bytes.start) && item.bytes.end <= fold.end)
            })
            .map(move |(index, item)| (item.utf16.clone(), self.find.active == Some(first + index)))
    }

    pub fn find_action(&mut self, action: FindAction) -> Option<FindFocus> {
        use FindAction::*;
        let action = match action {
            Key { input, in_field } => self.find.key(&input, in_field)?,
            Activate { control } => control.action()?,
            action => action,
        };
        let focus = match action {
            Open => {
                self.commit_composition();
                let selected = self.selected_text();
                if !self.find.visible {
                    if !selected.is_empty()
                        && !selected.contains(['\r', '\n'])
                        && self.find.last_match.as_ref() != Some(&self.text.selection())
                    {
                        let query = if self.find.regex {
                            regex::escape(selected)
                        } else {
                            selected.to_owned()
                        };
                        self.find.set_query(query);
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
                self.find.last_match = self
                    .find
                    .active
                    .map(|index| self.find.matches[index].bytes.clone());
                self.find.matches.clear();
                self.find.active = None;
                FindFocus::Editor
            }
            Query { query } => {
                self.find.set_query(query);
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
                let current = self
                    .find
                    .active
                    .filter(|&index| self.find.matches[index].bytes == self.text.selection());
                let count = self.find.matches.len();
                let index = current.map_or_else(
                    || self.find.near(self.text.selection().start, backwards),
                    |index| {
                        Some(if backwards {
                            index.checked_sub(1).unwrap_or(count - 1)
                        } else {
                            (index + 1) % count
                        })
                    },
                );
                self.select_find(index);
                FindFocus::Unchanged
            }
            Key { .. } | Activate { .. } => unreachable!(),
        };
        Some(focus)
    }

    fn update_find(&mut self, backwards: bool) {
        self.find.compile();
        self.find.refresh(&self.text);
        self.select_find(
            self.find
                .active
                .or_else(|| self.find.near(self.text.selection().start, backwards)),
        );
    }

    fn select_find(&mut self, index: Option<usize>) {
        self.find.active = index;
        if let Some(index) = index {
            let range = self.find.matches[index].bytes.clone();
            let count = self.folds.len();
            self.folds.retain(|fold| {
                range.start >= fold.end || range.end <= fold.start && !fold.contains(&range.start)
            });
            if count != self.folds.len() {
                self.display = None;
                self.revision += 1;
            }
            self.text.anchor = range.start;
            self.set_caret(range.end, true);
        }
    }
}
