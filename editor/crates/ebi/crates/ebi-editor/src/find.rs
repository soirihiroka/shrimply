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
    fn spec(self) -> (&'static str, &'static str, Option<FindAction>) {
        use FindControl::*;
        match self {
            Query => ("Find", "", None),
            Status => ("", "", None),
            CaseSensitive => (
                "Match case",
                "Aa",
                Some(FindAction::Toggle {
                    option: FindOption::CaseSensitive,
                }),
            ),
            WholeWord => (
                "Match whole word",
                "Ab",
                Some(FindAction::Toggle {
                    option: FindOption::WholeWord,
                }),
            ),
            Regex => (
                "Use regular expression",
                ".*",
                Some(FindAction::Toggle {
                    option: FindOption::Regex,
                }),
            ),
            Previous => ("Previous match", "↑", Some(FindAction::Previous)),
            Next => ("Next match", "↓", Some(FindAction::Next)),
            Close => ("Close find", "×", Some(FindAction::Close)),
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

fn step_index(index: usize, count: usize, backwards: bool, advance_forward: bool) -> usize {
    if backwards {
        index.checked_sub(1).unwrap_or(count - 1)
    } else {
        (index + usize::from(advance_forward)) % count
    }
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
        let word = |ch: char| ch.is_alphanumeric() || ch == '_';
        let (mut byte, mut utf16) = (0, 0);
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
        (count != 0).then(|| {
            let index = self
                .matches
                .partition_point(|item| item.bytes.start < offset);
            step_index(index, count, backwards, false)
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
        if let Some(action) = shortcut(input).and_then(FindAction::from_command) {
            return Some(action);
        }
        if primary {
            return None;
        }
        match input.key.as_str() {
            "Escape" | "Esc" | "\u{1b}" if self.visible => Some(FindAction::Close),
            "Enter" | "Return" | "\r" | "\n" if in_field => Some(if m.shift {
                FindAction::Previous
            } else {
                FindAction::Next
            }),
            _ => None,
        }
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
                (
                    control,
                    [
                        item.position[0],
                        item.position[1],
                        item.size[0],
                        item.size[1],
                    ],
                )
            })
            .collect()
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

    pub fn find_marks(
        &self,
        visible: Range<usize>,
    ) -> impl Iterator<Item = (Range<usize>, bool)> + '_ {
        let first = self
            .find
            .matches
            .partition_point(|m| m.utf16.end < visible.start);
        self.find.matches[first..]
            .iter()
            .enumerate()
            .take_while(move |(_, m)| m.utf16.start <= visible.end)
            .filter(|(_, m)| {
                !self
                    .folds
                    .iter()
                    .any(|f| f.contains(&m.bytes.start) && m.bytes.end <= f.end)
            })
            .map(move |(i, m)| (m.utf16.clone(), self.find.active == Some(first + i)))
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
                        && self.find.last_match.as_ref() != Some(&self.text.selection())
                    {
                        let query = if self.find.regex {
                            regex::escape(selected)
                        } else {
                            selected.to_owned()
                        };
                        self.find.field().synchronize(query);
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
                self.find.last_match = self.find.active.map(|i| self.find.matches[i].bytes.clone());
                self.find.matches.clear();
                self.find.active = None;
                FindFocus::Editor
            }
            Query { query } => {
                self.find.field().synchronize(query);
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
                    .filter(|&i| self.find.matches[i].bytes == self.text.selection());
                let count = self.find.matches.len();
                let index = current.map_or_else(
                    || self.find.near(self.text.selection().start, backwards),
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
            self.unfold_where(|f| {
                range.start >= f.end || range.end <= f.start && !f.contains(&range.start)
            });
            self.select_bytes(range.start, range.end);
        }
    }
}
