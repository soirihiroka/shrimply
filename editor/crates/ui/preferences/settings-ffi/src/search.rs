//! Indexes settings and shortcuts and exposes navigation targets.

use shrimply_preferences_core::remote::{
    ActionTarget, ControlKind, FormTarget, SearchResult, SettingsAction, SettingsDocument,
    SettingsRow,
};

fn action_terms<'a>(action: &'a SettingsAction, words: &mut Vec<&'a str>) {
    words.push(&action.label);
    if let ActionTarget::Form(FormTarget::Confirm(prompt)) = &action.target {
        words.push(&prompt.title);
        for choice in &prompt.choices {
            action_terms(choice, words);
        }
    }
}

fn row_terms<'a>(row: &'a SettingsRow, words: &mut Vec<&'a str>) {
    words.extend([row.label.as_str(), row.subtitle.as_str()]);
    words.extend(row.search_keywords.iter().map(String::as_str));
    match &row.kind {
        ControlKind::Text(display)
        | ControlKind::Font { display, .. }
        | ControlKind::Shortcut { display, .. } => words.push(display),
        ControlKind::Choice { display, choices, .. } => {
            words.push(display);
            for choice in choices {
                action_terms(choice, words);
            }
        }
        ControlKind::Actions(actions) => {
            for action in actions {
                action_terms(action, words);
            }
        }
        ControlKind::Loading
        | ControlKind::Toggle { .. }
        | ControlKind::Number { .. }
        | ControlKind::Color { .. }
        | ControlKind::List { .. } => {}
    }
}

fn matches_words(query: &str, words: &[&str]) -> bool {
    let haystack = words.join(" ").to_lowercase();
    query.split_whitespace().all(|word| haystack.contains(word))
}

pub(super) fn register(document: &mut SettingsDocument, query: &str) {
    if query.is_empty() {
        document.search_results = None;
        return;
    }
    let mut results = Vec::new();
    let mut push = |category: &str, label: &str, context: &str, icon: &str, section, row| {
        results.push(SearchResult {
            category: category.to_owned(),
            label: label.to_owned(),
            context: context.to_owned(),
            icon: icon.to_owned(),
            section,
            row,
        });
    };
    if let Some(header) = &document.header_action {
        let mut words = Vec::new();
        action_terms(&header.action, &mut words);
        if matches_words(query, &words)
            && let Some(page) = document
                .pages
                .iter()
                .find(|p| header.category.as_deref().is_none_or(|id| id == p.id))
        {
            push(&page.id, &header.action.label, "", &page.icon, 0, None);
        }
    }
    for page in &document.pages {
        if matches_words(query, &[&page.label]) {
            push(&page.id, &page.label, "", &page.icon, 0, None);
        }
        if !page.searchable {
            continue;
        }
        for (section, group) in page.groups.iter().enumerate() {
            if !group.label.is_empty()
                && group.label != page.label
                && matches_words(query, &[&page.label, &group.label])
            {
                push(&page.id, &group.label, &page.label, &page.icon, section, None);
            }
            let context = if group.label.is_empty() || group.label == page.label {
                page.label.clone()
            } else {
                format!("{} › {}", page.label, group.label)
            };
            if let Some(action) = &group.header_action
                && !action.label.is_empty()
            {
                let mut words = vec![page.label.as_str(), group.label.as_str()];
                action_terms(action, &mut words);
                if matches_words(query, &words) {
                    push(&page.id, &action.label, &context, &page.icon, section, None);
                }
            }
            for (index, row) in group.rows.iter().enumerate() {
                if row.label.is_empty() {
                    continue;
                }
                let mut words = vec![page.label.as_str(), group.label.as_str()];
                row_terms(row, &mut words);
                if matches_words(query, &words) {
                    push(&page.id, &row.label, &context, &page.icon, section, Some(index));
                }
            }
        }
    }
    document.search_results = Some(results);
}
