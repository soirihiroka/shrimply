use ebi_lang::editing::Completion;
use std::io::{self, Read, StdinLock, StdoutLock, Write};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[cfg(unix)]
#[path = "unix.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;

pub(super) enum Input {
    Line(String),
    Interrupted,
    Eof,
}

#[derive(Default)]
pub(super) struct Editor {
    history: Vec<String>,
}

impl Editor {
    pub(super) fn read_line(
        &mut self,
        input: &mut StdinLock<'_>,
        output: &mut StdoutLock<'_>,
        prompt: &str,
        complete: impl Fn(&str, usize) -> Option<Completion>,
    ) -> io::Result<Input> {
        let mode = platform::Mode::enter()?;
        let mut line = String::new();
        let mut cursor = 0;
        let mut history = self.history.len();
        let mut draft = String::new();
        let mut bytes = input.bytes();
        loop {
            redraw(output, prompt, &line, cursor, mode.columns())?;
            let Some(byte) = bytes.next().transpose()? else {
                writeln!(output)?;
                return Ok(Input::Eof);
            };
            let key = if byte == 27 {
                escape(&mut bytes)?
            } else {
                byte
            };
            match key {
                b'\r' | b'\n' => {
                    writeln!(output)?;
                    if !line.trim().is_empty() && self.history.last() != Some(&line) {
                        const MAX_HISTORY: usize = 128;
                        if self.history.len() == MAX_HISTORY {
                            self.history.remove(0);
                        }
                        self.history.push(line.clone());
                    }
                    return Ok(Input::Line(line));
                }
                3 => {
                    writeln!(output, "^C")?;
                    return Ok(Input::Interrupted);
                }
                4 if line.is_empty() => {
                    writeln!(output)?;
                    return Ok(Input::Eof);
                }
                b'\t' => {
                    if let Some(completion) = complete(&line, cursor) {
                        let mut candidates = completion.candidates.iter();
                        let first = &candidates.next().expect("nonempty completion").name;
                        let prefix = candidates.fold(first.as_str(), |prefix, candidate| {
                            let matched: usize = prefix
                                .chars()
                                .zip(candidate.name.chars())
                                .take_while(|(left, right)| left == right)
                                .map(|(character, _)| character.len_utf8())
                                .sum();
                            &prefix[..matched]
                        });
                        if prefix.len() > cursor - completion.replacement.start
                            || completion.candidates.len() == 1
                        {
                            cursor = completion.replacement.start + prefix.len();
                            line.replace_range(completion.replacement, prefix);
                        } else {
                            writeln!(output)?;
                            for candidate in completion.candidates {
                                writeln!(output, "{}", candidate.name)?;
                            }
                        }
                    }
                }
                UP | DOWN => {
                    if history == self.history.len() {
                        draft.clone_from(&line);
                    }
                    history = if key == UP {
                        history.saturating_sub(1)
                    } else {
                        (history + 1).min(self.history.len())
                    };
                    line.clone_from(self.history.get(history).unwrap_or(&draft));
                    cursor = line.len();
                }
                HOME | 1 => cursor = 0,
                END | 5 => cursor = line.len(),
                LEFT | RIGHT | 8 | 127 | DELETE | 4 => {
                    let next = if matches!(key, LEFT | 8 | 127) {
                        line[..cursor]
                            .grapheme_indices(true)
                            .next_back()
                            .map_or(0, |(index, _)| index)
                    } else {
                        cursor + line[cursor..].graphemes(true).next().map_or(0, str::len)
                    };
                    if !matches!(key, LEFT | RIGHT) {
                        line.replace_range(cursor.min(next)..cursor.max(next), "");
                    }
                    cursor = if matches!(key, DELETE | 4) {
                        cursor
                    } else {
                        next
                    };
                }
                0..=31 => {}
                value => {
                    let mut encoded = [value, 0, 0, 0];
                    let length = match value {
                        0xc2..=0xdf => 2,
                        0xe0..=0xef => 3,
                        0xf0..=0xf4 => 4,
                        _ => 1,
                    };
                    for byte in &mut encoded[1..length] {
                        *byte = bytes.next().transpose()?.unwrap_or(0);
                    }
                    if let Ok(text) = std::str::from_utf8(&encoded[..length])
                        && !text.chars().any(char::is_control)
                        && line.len() + text.len() <= ebi_lang::Limits::default().max_source_bytes
                    {
                        line.insert_str(cursor, text);
                        cursor += text.len();
                    }
                }
            }
        }
    }
}

// Non-UTF-8 bytes reserved for decoded terminal motion keys.
const UP: u8 = 0x80;
const DOWN: u8 = 0x81;
const RIGHT: u8 = 0x82;
const LEFT: u8 = 0x83;
const HOME: u8 = 0x84;
const END: u8 = 0x85;
const DELETE: u8 = 0x86;

fn escape(bytes: &mut impl Iterator<Item = io::Result<u8>>) -> io::Result<u8> {
    let first = bytes.next().transpose()?.unwrap_or(0);
    if !matches!(first, b'[' | b'O') {
        return Ok(first);
    }
    let mut parameter = 0;
    while let Some(byte) = bytes.next().transpose()? {
        match byte {
            b'0'..=b'9' if parameter == 0 => parameter = byte,
            b'@'..=b'~' => {
                return Ok(match byte {
                    b'A' => UP,
                    b'B' => DOWN,
                    b'C' => RIGHT,
                    b'D' => LEFT,
                    b'H' => HOME,
                    b'F' => END,
                    b'~' => match parameter {
                        b'1' | b'7' => HOME,
                        b'3' => DELETE,
                        b'4' | b'8' => END,
                        _ => 0,
                    },
                    _ => 0,
                });
            }
            _ => {}
        }
    }
    Ok(0)
}

fn redraw(
    output: &mut impl Write,
    prompt: &str,
    line: &str,
    cursor: usize,
    columns: usize,
) -> io::Result<()> {
    // Keep the editable text on one screen row, including at the right margin.
    let width = columns.saturating_sub(prompt.len() + 1);
    let mut start = cursor;
    let mut before = 0;
    for (index, cluster) in line[..cursor].grapheme_indices(true).rev() {
        let next = before + cluster.width();
        if next > width {
            break;
        }
        (start, before) = (index, next);
    }
    let mut end = cursor;
    let mut visible = before;
    for cluster in line[cursor..].graphemes(true) {
        visible += cluster.width();
        if visible > width {
            break;
        }
        end += cluster.len();
    }
    write!(output, "\r\x1b[2K{prompt}{}", &line[start..end])?;
    if end != cursor {
        let after = line[cursor..end].width();
        if after != 0 {
            write!(output, "\x1b[{after}D")?;
        }
    }
    output.flush()
}
