use super::*;

#[derive(Clone, Copy)]
enum Mode {
    Normal,
    Insert,
    Visual { anchor: usize, lines: bool },
}

pub(super) fn edit(
    source: &str,
    mut cursor: usize,
    mut keys: &str,
    context: &mut Context<'_>,
) -> Result<(String, Option<Bytes<usize>>), String> {
    context.charge_work(source.len().saturating_add(keys.len()))?;
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut text = source.to_owned();
    let mut mode = Mode::Normal;
    while let Some(mut key) = next_key(&mut keys) {
        if matches!(mode, Mode::Insert) {
            match key {
                '\x1b' => {
                    cursor = previous(&text, cursor).max(line(&text, cursor).start);
                    mode = Mode::Normal;
                }
                '\x08' => {
                    let start = previous(&text, cursor);
                    replace(&mut text, start..cursor, "", context)?;
                    cursor = cursor_boundary(&text, start);
                }
                key => {
                    let mut bytes = [0; 4];
                    let insert = if key == '\n' {
                        newline
                    } else {
                        key.encode_utf8(&mut bytes)
                    };
                    replace(&mut text, cursor..cursor, insert, context)?;
                    cursor += insert.len();
                }
            }
            continue;
        }

        let mut count = 1usize;
        let counted = matches!(key, '1'..='9');
        if counted {
            count = key.to_digit(10).unwrap() as usize;
            while let Some(digit) = keys.chars().next().and_then(|c| c.to_digit(10)) {
                keys = &keys[1..];
                count = count
                    .checked_mul(10)
                    .and_then(|count| count.checked_add(digit as usize))
                    .ok_or("Vim key count exceeds the supported range")?;
            }
            key = next_key(&mut keys).ok_or("Vim key count needs a following command")?;
        }
        if counted && matches!(key, 'v' | 'V' | 'i' | 'a' | 'I' | 'A' | 'o' | 'O' | '\x1b') {
            return Err(format!("Vim key '{key}' does not support a count"));
        }
        context.charge_work(text.len().saturating_add(1).saturating_mul(count))?;
        let visual = match mode {
            Mode::Visual { anchor, lines } => Some(selection(&text, anchor, cursor, lines)),
            _ => None,
        };
        match key {
            '\x1b' => mode = Mode::Normal,
            'v' | 'V' => {
                let lines = key == 'V';
                mode = match mode {
                    Mode::Visual { lines: same, .. } if same == lines => Mode::Normal,
                    Mode::Visual { anchor, .. } => Mode::Visual { anchor, lines },
                    _ => Mode::Visual {
                        anchor: cursor,
                        lines,
                    },
                };
            }
            'd' | 'c' | 'x' => {
                let mut linewise = matches!(mode, Mode::Visual { lines: true, .. });
                let mut delete = if let Some(visual) = visual {
                    visual
                } else if key == 'x' {
                    let end = line(&text, cursor).end;
                    cursor..(0..count).fold(cursor, |at, _| next(&text, at).min(end))
                } else {
                    let motion_key = next_key(&mut keys)
                        .ok_or("Vim delete/change needs a motion or selection")?;
                    if motion_key == key {
                        linewise = true;
                        let mut end = line(&text, cursor).end;
                        for _ in 1..count {
                            end = line(&text, next(&text, end)).end;
                        }
                        line(&text, cursor).start..next(&text, end)
                    } else if key == 'c'
                        && motion_key == 'w'
                        && matches!(class(&text, cursor), Some(1 | 2))
                    {
                        let mut start = cursor;
                        for _ in 1..count {
                            start = word(&text, start, 'w');
                        }
                        cursor..word_end(&text, start)
                    } else {
                        let target = motion(&text, cursor, motion_key, count, counted, &mut keys)?;
                        if matches!(motion_key, 'j' | 'k' | 'g' | 'G') {
                            linewise = true;
                            selection(&text, cursor, target, true)
                        } else {
                            let mut end = cursor.max(target);
                            if matches!(motion_key, '$' | 'e') && end < line(&text, end).end {
                                end = next(&text, end);
                            }
                            cursor.min(target)..end
                        }
                    }
                };
                if linewise && !delete.is_empty() {
                    if key == 'c' {
                        delete.end = line(&text, previous(&text, delete.end)).end;
                    } else if delete.end == text.len() && !text.ends_with('\n') {
                        delete.start = previous(&text, delete.start);
                    }
                }
                cursor = delete.start;
                replace(&mut text, delete, "", context)?;
                cursor = cursor_boundary(&text, cursor);
                mode = if key == 'c' {
                    Mode::Insert
                } else {
                    Mode::Normal
                };
                if matches!(mode, Mode::Normal) {
                    cursor = normal_cursor(&text, cursor);
                }
            }
            'i' | 'a' | 'I' | 'A' | 'o' | 'O' if visual.is_none() => {
                let row = line(&text, cursor);
                cursor = match key {
                    'a' => next(&text, cursor).min(row.end),
                    'I' => first_nonblank(&text, row),
                    'A' | 'o' => row.end,
                    'O' => row.start,
                    _ => cursor,
                };
                if matches!(key, 'o' | 'O') {
                    replace(&mut text, cursor..cursor, newline, context)?;
                    if key == 'o' {
                        cursor += newline.len();
                    }
                }
                mode = Mode::Insert;
            }
            'r' if visual.is_none() => {
                let replacement =
                    next_key(&mut keys).ok_or("Vim r needs a replacement character")?;
                if matches!(replacement, '\x1b' | '\x08' | '\n' | '\r') {
                    return Err("Vim r requires a single non-newline character".into());
                }
                let row = line(&text, cursor);
                let original = &text[cursor..row.end];
                let end = original
                    .char_indices()
                    .nth(count)
                    .map_or(original.len(), |(at, _)| at);
                if original[..end].chars().count() < count {
                    return Err("Vim r exceeds the characters remaining on the line".into());
                }
                let size = count.saturating_mul(replacement.len_utf8());
                if size > MAX_CODE_BYTES - (text.len() - end) {
                    return Err("edited source exceeds the code byte budget".into());
                }
                let mut bytes = [0; 4];
                let replacement = replacement.encode_utf8(&mut bytes).repeat(count);
                replace(&mut text, cursor..cursor + end, &replacement, context)?;
                cursor += replacement.len() / count * (count - 1);
            }
            _ => {
                cursor = motion(&text, cursor, key, count, counted, &mut keys)?;
                cursor = normal_cursor(&text, cursor);
            }
        }
    }
    let visual = match mode {
        Mode::Visual { anchor, lines } => {
            let range = selection(&text, anchor, cursor, lines);
            (!range.is_empty()).then_some(range)
        }
        _ => None,
    };
    Ok((text, visual))
}

fn next_key(keys: &mut &str) -> Option<char> {
    for (notation, key) in [
        ("<Esc>", '\x1b'),
        ("<CR>", '\n'),
        ("<Enter>", '\n'),
        ("\r\n", '\n'),
        ("\r", '\n'),
        ("<BS>", '\x08'),
        ("<Tab>", '\t'),
        ("<lt>", '<'),
    ] {
        if let Some(rest) = keys.strip_prefix(notation) {
            *keys = rest;
            return Some(key);
        }
    }
    let key = keys.chars().next()?;
    *keys = &keys[key.len_utf8()..];
    Some(key)
}

fn replace(
    text: &mut String,
    range: Bytes<usize>,
    replacement: &str,
    context: &mut Context<'_>,
) -> Result<(), String> {
    if replacement.len() > MAX_CODE_BYTES - (text.len() - range.len()) {
        return Err("edited source exceeds the code byte budget".into());
    }
    context.charge_work(replacement.len().saturating_add(text.len() - range.start))?;
    text.replace_range(range, replacement);
    Ok(())
}

fn next(text: &str, at: usize) -> usize {
    if text[at..].starts_with("\r\n") {
        at + 2
    } else {
        at + text[at..].chars().next().map_or(0, char::len_utf8)
    }
}

fn previous(text: &str, at: usize) -> usize {
    if text[..at].ends_with("\r\n") {
        at - 2
    } else {
        at - text[..at].chars().next_back().map_or(0, char::len_utf8)
    }
}

fn cursor_boundary(text: &str, at: usize) -> usize {
    if text[..at].ends_with('\r') && text[at..].starts_with('\n') {
        at - 1
    } else {
        at
    }
}

fn line(text: &str, at: usize) -> Bytes<usize> {
    let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
    let end = text[at..].find('\n').map_or(text.len(), |end| {
        let end = at + end;
        end - usize::from(text.as_bytes().get(end.wrapping_sub(1)) == Some(&b'\r'))
    });
    start..end
}

fn normal_cursor(text: &str, at: usize) -> usize {
    let row = line(text, at);
    if at == row.end && !row.is_empty() {
        previous(text, at)
    } else {
        at
    }
}

fn first_nonblank(text: &str, row: Bytes<usize>) -> usize {
    let start = row.start;
    start + text[row].find(|c: char| !c.is_whitespace()).unwrap_or(0)
}

fn selection(text: &str, anchor: usize, cursor: usize, lines: bool) -> Bytes<usize> {
    let start = anchor.min(cursor);
    let end = anchor.max(cursor);
    if lines {
        line(text, start).start..next(text, line(text, end).end)
    } else {
        start..next(text, end)
    }
}

fn class(text: &str, at: usize) -> Option<u8> {
    text[at..].chars().next().map(|c| {
        if c.is_whitespace() {
            0
        } else if c.is_alphanumeric() || c == '_' {
            1
        } else {
            2
        }
    })
}

fn word_end(text: &str, mut at: usize) -> usize {
    if let Some(current @ (1 | 2)) = class(text, at) {
        while class(text, at) == Some(current) {
            at = next(text, at);
        }
    }
    at
}

fn word(text: &str, mut at: usize, key: char) -> usize {
    if key == 'b' {
        at = previous(text, at);
        while at > 0 && class(text, at) == Some(0) {
            at = previous(text, at);
        }
        while at > 0 && class(text, previous(text, at)) == class(text, at) {
            at = previous(text, at);
        }
    } else {
        if key == 'e' {
            at = next(text, at);
        } else {
            at = word_end(text, at);
        }
        while class(text, at) == Some(0) {
            at = next(text, at);
        }
        if key == 'e' && at < text.len() {
            at = previous(text, word_end(text, at));
        }
    }
    at
}

fn motion(
    text: &str,
    at: usize,
    key: char,
    count: usize,
    counted: bool,
    keys: &mut &str,
) -> Result<usize, String> {
    let row = line(text, at);
    let mut cursor = at;
    match key {
        'h' | 'l' => {
            for _ in 0..count {
                cursor = if key == 'h' {
                    previous(text, cursor).max(row.start)
                } else {
                    next(text, cursor).min(normal_cursor(text, row.end))
                };
            }
        }
        'j' | 'k' => {
            let column = text[row.start..at].chars().count();
            for _ in 0..count {
                let row = line(text, cursor);
                let next_row = if key == 'j' {
                    next(text, row.end)
                } else {
                    previous(text, row.start)
                };
                let target = line(text, next_row);
                if row.start == target.start {
                    break;
                }
                cursor = target.start
                    + text[target.clone()].char_indices().nth(column).map_or_else(
                        || normal_cursor(text, target.end) - target.start,
                        |(at, _)| at,
                    );
            }
        }
        '0' => cursor = row.start,
        '^' => cursor = first_nonblank(text, row),
        '$' => cursor = normal_cursor(text, row.end),
        'w' | 'b' | 'e' => {
            for _ in 0..count {
                cursor = word(text, cursor, key);
            }
        }
        'g' | 'G' => {
            if key == 'g' {
                if let Some(rest) = keys.strip_prefix('g') {
                    *keys = rest;
                } else {
                    return Err("Vim g requires a second g".into());
                }
            }
            let last = text
                .strip_suffix('\n')
                .unwrap_or(text)
                .rfind('\n')
                .map_or(0, |at| at + 1);
            cursor = if key == 'G' && !counted {
                last
            } else if count == 1 {
                0
            } else {
                text.match_indices('\n')
                    .nth(count - 2)
                    .map_or(last, |(at, _)| (at + 1).min(last))
            };
            cursor = first_nonblank(text, line(text, cursor));
        }
        _ => return Err(format!("unsupported Vim key '{key}'")),
    }
    Ok(cursor)
}
