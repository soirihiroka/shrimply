use std::collections::HashSet;

use regex::{Captures, Regex, RegexBuilder};
use serde_json::json;
use shrimply_project_document::project::{ItemMut, Project, VideoItemContent};
use shrimply_property_model::{InlineStyle, timeline_value::TimelineBase};

use crate::{edit::MutationResult, protocol::*, query, text};

enum ReplacementPart {
    Literal(String),
    Capture(usize),
}

pub(crate) fn apply(
    project: &mut Project,
    request: &TextReplaceRequest,
) -> Result<MutationResult, String> {
    if !request.all
        && request.addresses.as_ref().is_none_or(Vec::is_empty)
        && request.track_id.is_none()
        && request.range.is_none()
    {
        return Err("text replacement requires addresses, track_id, range, or all=true".into());
    }
    if request
        .range
        .as_ref()
        .is_some_and(|r| r.end_frame <= r.start_frame)
    {
        return Err("range must have a positive duration".into());
    }
    let (regex, parts, global) = replacement(request)?;
    let addresses = if let Some(addresses) = &request.addresses {
        for addr in addresses {
            if project.item(addr).is_none() {
                return Err("clip was not found in the live project".into());
            }
        }
        addresses.clone()
    } else {
        query::query_clips_in_project(
            project,
            &QueryClipsRequest {
                all: true,
                scope: Some(request.scope.clone().unwrap_or_default()),
                recursive: request.recursive,
                track_id: request.track_id,
                range: request.range.clone(),
                range_match: RangeMatch::Overlaps,
                ..Default::default()
            },
        )?
        .clips
        .into_iter()
        .map(|c| c.address)
        .collect()
    };
    let mut seen = HashSet::new();
    let mut changed_item_ids = Vec::new();
    let mut diffs = Vec::new();
    let (mut replacements, mut matched_values) = (0, 0);
    for address in addresses {
        if !seen.insert((address.kind(), address.track_id(), address.item_id())) {
            continue;
        }
        let before = diffs.len();
        {
            let mut apply_text =
                |value: &mut String,
                 property: String,
                 mut styles: Option<&mut Vec<InlineStyle>>| {
                    let mut delta = 0isize;
                    let mut count = 0;
                    let sub = |caps: &Captures<'_>| {
                        count += 1;
                        let replacement = expand(&parts, caps);
                        if let Some(styles) = styles.as_deref_mut()
                            && !styles.is_empty()
                            && replacement != caps[0]
                        {
                            let matched = caps.get(0).expect("regex match");
                            let start = matched
                                .start()
                                .checked_add_signed(delta)
                                .expect("replacement offset");
                            InlineStyle::replace_range(
                                styles,
                                start..start + matched.len(),
                                replacement.len(),
                            );
                            delta += replacement.len() as isize - matched.len() as isize;
                        }
                        replacement
                    };
                    let after = if global {
                        regex.replace_all(value, sub)
                    } else {
                        regex.replace(value, sub)
                    };
                    if count == 0 {
                        return;
                    }
                    matched_values += 1;
                    replacements += count;
                    if after.as_ref() != value.as_str() {
                        let after = after.into_owned();
                        diffs.push(json!({"address": address, "property": property, "before": value, "after": after, "replacements": count}));
                        *value = after;
                    }
                };
            match project
                .item_mut(&address)
                .ok_or("text target was not found")?
            {
                ItemMut::Comment(i) => apply_text(&mut i.text, "/text".into(), None),
                ItemMut::Caption(i) => apply_text(&mut i.text, "/text".into(), None),
                ItemMut::Video(i) => {
                    if let VideoItemContent::Text(text) = &mut i.content {
                        match &mut text.text.base {
                            TimelineBase::Const(v) => apply_text(
                                v,
                                "/content/text/base/const".into(),
                                Some(&mut text.inline_styles),
                            ),
                            TimelineBase::Keyframes(keys) => {
                                for (idx, k) in keys.iter_mut().enumerate() {
                                    apply_text(
                                        &mut k.value,
                                        format!("/content/text/base/keyframes/{idx}/value"),
                                        None,
                                    );
                                }
                            }
                        }
                    }
                }
                ItemMut::Audio(_) => {}
            }
        }
        if diffs.len() != before {
            changed_item_ids.push(address.item_id());
        }
    }
    Ok(MutationResult {
        changed_item_ids,
        details: Some(
            json!({"matched_values": matched_values, "replacements": replacements, "changes": diffs}),
        ),
        ..Default::default()
    })
}

fn replacement(
    request: &TextReplaceRequest,
) -> Result<(Regex, Vec<ReplacementPart>, bool), String> {
    if let Some(expr) = &request.expression {
        if request.find.is_some() || request.replace.is_some() {
            return Err("expression conflicts with find/replace".into());
        }
        let mut chars = expr.chars();
        if chars.next() != Some('s') {
            return Err("only sed-style substitution is supported".into());
        }
        let delim = chars
            .next()
            .filter(|c| c.is_ascii_punctuation() && *c != '\\')
            .ok_or("substitution requires a punctuation delimiter")?;
        let (mut parts, mut part) = (Vec::new(), String::new());
        while let Some(ch) = chars.next() {
            if ch == delim {
                parts.push(std::mem::take(&mut part));
                if parts.len() == 2 {
                    break;
                }
            } else if ch == '\\' {
                let next = chars.next().ok_or("unfinished substitution escape")?;
                if next == delim {
                    if parts.is_empty() {
                        part.push_str(&regex::escape(&next.to_string()));
                    } else {
                        if next == '&' {
                            part.push('\\');
                        }
                        part.push(next);
                    }
                } else {
                    part.push('\\');
                    part.push(next);
                }
            } else {
                part.push(ch);
            }
        }
        if parts.len() != 2 || parts[0].is_empty() {
            return Err("expected s/pattern/replacement/gi with a nonempty pattern".into());
        }
        let flags: String = chars.collect();
        if flags.chars().any(|f| !matches!(f, 'g' | 'i')) {
            return Err("only g and i substitution flags are supported".into());
        }
        let regex = RegexBuilder::new(&parts[0])
            .case_insensitive(request.ignore_case || flags.contains('i'))
            .build()
            .map_err(text)?;
        let parsed = parse_sed_replacement(&parts[1], regex.captures_len())?;
        Ok((regex, parsed, request.global || flags.contains('g')))
    } else {
        let find = request
            .find
            .as_ref()
            .filter(|f| !f.is_empty())
            .ok_or("a nonempty find string is required")?;
        let replace = request
            .replace
            .clone()
            .ok_or("replace is required (use an empty string to delete)")?;
        let regex = RegexBuilder::new(&regex::escape(find))
            .case_insensitive(request.ignore_case)
            .build()
            .map_err(text)?;
        Ok((
            regex,
            vec![ReplacementPart::Literal(replace)],
            request.global,
        ))
    }
}

fn parse_sed_replacement(
    replacement: &str,
    captures: usize,
) -> Result<Vec<ReplacementPart>, String> {
    let (mut parts, mut literal) = (Vec::new(), String::new());
    let mut chars = replacement.chars();
    let flush = |parts: &mut Vec<ReplacementPart>, literal: &mut String| {
        if !literal.is_empty() {
            parts.push(ReplacementPart::Literal(std::mem::take(literal)));
        }
    };
    while let Some(ch) = chars.next() {
        match ch {
            '&' => {
                flush(&mut parts, &mut literal);
                parts.push(ReplacementPart::Capture(0));
            }
            '\\' => match chars.next() {
                Some(d) if d.is_ascii_digit() => {
                    let index = (d as u8 - b'0') as usize;
                    if index >= captures {
                        return Err(format!("replacement refers to missing capture \\{d}"));
                    }
                    flush(&mut parts, &mut literal);
                    parts.push(ReplacementPart::Capture(index));
                }
                Some(lit @ ('&' | '\\')) => literal.push(lit),
                _ => {
                    return Err(
                        "replacement supports &, \\0 through \\9, \\&, and \\\\ only".into(),
                    );
                }
            },
            lit => literal.push(lit),
        }
    }
    flush(&mut parts, &mut literal);
    Ok(parts)
}

fn expand(parts: &[ReplacementPart], captures: &Captures<'_>) -> String {
    let mut result = String::new();
    for part in parts {
        match part {
            ReplacementPart::Literal(s) => result.push_str(s),
            ReplacementPart::Capture(i) => {
                if let Some(m) = captures.get(*i) {
                    result.push_str(m.as_str());
                }
            }
        }
    }
    result
}
