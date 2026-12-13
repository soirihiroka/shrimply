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
        let (mut line, mut draft) = (String::new(), String::new());
        let (mut cursor, mut history) = (0, self.history.len());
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
                        if self.history.len() == 128 {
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
                        let mut items = completion.candidates.iter();
                        let first = &items.next().expect("nonempty completion").name;
                        let prefix = items.fold(first.as_str(), |p, c| {
                            let len: usize = p
                                .chars()
                                .zip(c.name.chars())
                                .take_while(|(a, b)| a == b)
                                .map(|(ch, _)| ch.len_utf8())
                                .sum();
                            &p[..len]
                        });
                        if prefix.len() > cursor - completion.replacement.start
                            || completion.candidates.len() == 1
                        {
                            cursor = completion.replacement.start + prefix.len();
                            line.replace_range(completion.replacement, prefix);
                        } else {
                            writeln!(output)?;
                            for c in completion.candidates {
                                writeln!(output, "{}", c.name)?;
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
                            .map_or(0, |(i, _)| i)
                    } else {
                        cursor + line[cursor..].graphemes(true).next().map_or(0, str::len)
                    };
                    if !matches!(key, LEFT | RIGHT) {
                        line.replace_range(cursor.min(next)..cursor.max(next), "");
                    }
                    if !matches!(key, DELETE | 4) {
                        cursor = next;
                    }
                }
                0..=31 => {}
                value => {
                    let mut encoded = [value, 0, 0, 0];
                    let len = match value {
                        0xc2..=0xdf => 2,
                        0xe0..=0xef => 3,
                        0xf0..=0xf4 => 4,
                        _ => 1,
                    };
                    for b in &mut encoded[1..len] {
                        *b = bytes.next().transpose()?.unwrap_or(0);
                    }
                    if let Ok(text) = std::str::from_utf8(&encoded[..len])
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
    let mut param = 0;
    while let Some(byte) = bytes.next().transpose()? {
        match byte {
            b'0'..=b'9' if param == 0 => param = byte,
            b'@'..=b'~' => {
                return Ok(match byte {
                    b'A' => UP,
                    b'B' => DOWN,
                    b'C' => RIGHT,
                    b'D' => LEFT,
                    b'H' => HOME,
                    b'F' => END,
                    b'~' => match param {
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
    let width = columns.saturating_sub(prompt.len() + 1);
    let (mut start, mut before) = (cursor, 0);
    for (index, cluster) in line[..cursor].grapheme_indices(true).rev() {
        let next = before + cluster.width();
        if next > width {
            break;
        }
        (start, before) = (index, next);
    }
    let (mut end, mut visible) = (cursor, before);
    for cluster in line[cursor..].graphemes(true) {
        visible += cluster.width();
        if visible > width {
            break;
        }
        end += cluster.len();
    }
    write!(output, "\r\x1b[2K{prompt}{}", &line[start..end])?;
    let after = if end != cursor {
        line[cursor..end].width()
    } else {
        0
    };
    if after != 0 {
        write!(output, "\x1b[{after}D")?;
    }
    output.flush()
}
