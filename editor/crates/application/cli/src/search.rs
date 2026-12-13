use serde_json::{Value, json};
use shrimply_editing_api::commands::COMMANDS;
use std::collections::BTreeSet;

const MAX_MATCHES: usize = 5;
const PATH_WEIGHT: usize = 8;
const SUMMARY_WEIGHT: usize = 3;
const ARGUMENT_WEIGHT: usize = 1;

pub fn search(query: &str) -> Value {
    let query = terms(query);
    let mut matches = Vec::new();
    let mut score_add = |path: String, summary: &str, path_text: &str, args: &BTreeSet<String>| {
        let (pt, st) = (terms_for(path_text), terms_for(summary));
        let score: usize = query
            .iter()
            .map(|t| {
                usize::from(pt.contains(t)) * PATH_WEIGHT
                    + usize::from(st.contains(t)) * SUMMARY_WEIGHT
                    + usize::from(args.contains(t)) * ARGUMENT_WEIGHT
            })
            .sum();
        if score > 0 {
            matches.push((score, path, summary.to_owned()));
        }
    };
    for cmd in COMMANDS {
        let args = terms_for(&(cmd.schema)().as_value().to_string());
        score_add(cmd.path.to_owned(), cmd.summary, cmd.path, &args);
    }
    let ebi_opts = terms_for(
        &ebi_cli::OPTIONS
            .iter()
            .map(|o| format!("{} {}", o.name, o.summary))
            .collect::<Vec<_>>()
            .join(" "),
    );
    for cmd in ebi_cli::COMMANDS {
        let path = format!("ebi {}", cmd.name);
        score_add(path.clone(), cmd.summary, &path, &ebi_opts);
    }
    score_add(
        "ebi lsp".into(),
        crate::lsp::SUMMARY,
        "ebi lsp language server",
        &BTreeSet::new(),
    );
    matches.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    Value::Array(
        matches
            .into_iter()
            .take(MAX_MATCHES)
            .map(|(_, path, summary)| json!({"command":format!("shrimply {path}"),"summary":summary}))
            .collect(),
    )
}

fn terms_for(text: &str) -> BTreeSet<String> {
    terms(text).into_iter().collect()
}

fn terms(text: &str) -> Vec<String> {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter_map(|word| {
            let word = word.to_lowercase();
            let word = match word.as_str() {
                "the" | "a" | "an" | "to" | "of" | "in" | "and" | "my" | "i" | "want" | "how"
                | "can" | "do" | "with" | "for" | "on" | "all" => return None,
                "remove" | "erase" => "delete",
                "add" | "put" => "insert",
                "subtitle" | "subtitles" | "captions" => "caption",
                "words" | "word" | "lettering" => "text",
                "transcript" | "transcription" => "transcribe",
                "speech" | "voice" | "speak" => "tts",
                "cut" => "split",
                "shorten" | "shorter" | "lengthen" | "longer" => "trim",
                "export" | "encode" => "render",
                "rotate" | "rotation" | "scale" | "zoom" => "transform",
                "hide" | "mute" | "unmute" => "enabled",
                "copy" => "duplicate",
                "swap" | "substitute" | "substitution" => "replace",
                "picture" | "screenshot" | "image" => "frame",
                "inspect" | "show" | "read" => "get",
                "search" | "find" | "enumerate" => "list",
                _ => &word,
            };
            Some(word.strip_suffix('s').unwrap_or(word).to_owned())
        })
        .collect()
}
