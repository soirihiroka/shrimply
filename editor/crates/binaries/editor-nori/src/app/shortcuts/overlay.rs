use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const PRESETS: &[(&str, &str)] = &[
    ("Shrimply", include_str!("../../../shortcuts/shrimply.toml")),
    (
        "Premiere Pro",
        include_str!("../../../shortcuts/premiere.toml"),
    ),
    (
        "DaVinci Resolve",
        include_str!("../../../shortcuts/resolve.toml"),
    ),
    (
        "Final Cut Pro",
        include_str!("../../../shortcuts/final-cut.toml"),
    ),
    ("Kdenlive", include_str!("../../../shortcuts/kdenlive.toml")),
    ("VEGAS Pro", include_str!("../../../shortcuts/vegas.toml")),
    ("CapCut", include_str!("../../../shortcuts/capcut.toml")),
    ("Windows", include_str!("../../../shortcuts/windows.toml")),
    ("Bog", include_str!("../../../shortcuts/bog.toml")),
];

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
pub enum BindingValue {
    Single(String),
    Multiple(Vec<String>),
}

impl From<Vec<String>> for BindingValue {
    fn from(value: Vec<String>) -> Self {
        match value.len() {
            0 => Self::Single(String::new()),
            1 => Self::Single(value.into_iter().next().unwrap()),
            _ => Self::Multiple(value),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Overlay {
    pub bindings: BTreeMap<String, BindingValue>,
}

pub fn decode(source: &str) -> Result<BTreeMap<String, Vec<String>>, String> {
    let file: Overlay = toml::from_str(source).map_err(|e| e.to_string())?;
    file.bindings
        .into_iter()
        .map(|(id, value)| {
            let raw = match value {
                BindingValue::Single(s) if s.is_empty() => Vec::new(),
                BindingValue::Single(s) => vec![s],
                BindingValue::Multiple(list) => list,
            };
            let mut chords = Vec::with_capacity(raw.len());
            for entry in raw {
                let chord = entry
                    .parse::<super::input::shortcut::Chord>()
                    .map_err(|_| format!("Invalid shortcut for {id}: {entry}"))?;
                let canonical = chord.to_string();
                if !chords.contains(&canonical) {
                    chords.push(canonical);
                }
            }
            Ok((id, chords))
        })
        .collect()
}
