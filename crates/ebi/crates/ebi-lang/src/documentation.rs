//! Documentation shared by authored functions and native declarations.
use std::{collections::BTreeMap, fmt::Write};

#[derive(Default)]
pub struct Documentation {
    summary: String,
    parameters: BTreeMap<String, String>,
    sections: Vec<(&'static str, String)>,
}

impl Documentation {
    pub fn parse(text: &str) -> Self {
        Self::from_lines(text.lines())
    }

    pub fn from_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        let mut docs = Self::default();
        enum Paragraph {
            Summary,
            Parameter(String),
            Section,
        }
        let mut paragraph = Paragraph::Summary;
        let mut fence = None;
        for mut line in lines {
            let trimmed = line.trim_start();
            if fence.is_none() {
                let (tag, rest) = trimmed
                    .split_once(char::is_whitespace)
                    .unwrap_or((trimmed, ""));
                let rest = rest.trim_start();
                let title = match tag {
                    "@example" => Some("Example"),
                    "@returns" | "@return" => Some("Returns"),
                    _ => None,
                };
                if let Some(title) = title {
                    docs.sections.push((title, String::new()));
                    paragraph = Paragraph::Section;
                    line = rest;
                } else if tag == "@param" && !rest.is_empty() {
                    let (name, description) =
                        rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                    paragraph = Paragraph::Parameter(name.into());
                    line = description
                        .trim_start()
                        .trim_start_matches("- ")
                        .trim_start();
                }
            }
            if let Some(marker) = ["```", "~~~"]
                .into_iter()
                .find(|marker| line.trim_start().starts_with(marker))
            {
                if fence == Some(marker) {
                    fence = None;
                } else if fence.is_none() {
                    fence = Some(marker);
                }
            }
            let output = match &paragraph {
                Paragraph::Summary => &mut docs.summary,
                Paragraph::Parameter(name) => docs.parameters.entry(name.clone()).or_default(),
                Paragraph::Section => {
                    &mut docs.sections.last_mut().expect("tag opened a section").1
                }
            };
            if !line.is_empty() || !output.is_empty() {
                let _ = writeln!(output, "{line}");
            }
        }
        docs
    }

    pub fn parameter(&self, name: &str) -> Option<&str> {
        self.parameters
            .get(name)
            .map(|description| description.trim_end())
    }

    pub fn markdown(&self, parameters: bool) -> Option<String> {
        let mut text = self.summary.trim_end().to_owned();
        if parameters && !self.parameters.is_empty() {
            text.push_str("\n\n");
            for (name, description) in &self.parameters {
                let _ = writeln!(text, "- `{name}` — {}", description.trim_end());
            }
        }
        for (title, body) in &self.sections {
            let _ = write!(text, "\n\n**{title}**\n\n{}", body.trim_end());
        }
        (!text.is_empty()).then(|| text.trim().to_owned())
    }
}
