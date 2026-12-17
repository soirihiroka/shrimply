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
#[serde(deny_unknown_fields)]
pub struct Overlay {
    pub bindings: BTreeMap<String, String>,
}

pub fn decode(source: &str) -> Result<BTreeMap<String, Option<String>>, String> {
    let file: Overlay = toml::from_str(source).map_err(|e| e.to_string())?;
    file.bindings
        .into_iter()
        .map(|(id, value)| {
            let key = if value.is_empty() {
                None
            } else {
                let chord = value
                    .parse::<super::input::shortcut::Chord>()
                    .map_err(|_| format!("Invalid shortcut for {id}: {value}"))?;
                Some(chord.to_string())
            };
            Ok((id, key))
        })
        .collect()
}
