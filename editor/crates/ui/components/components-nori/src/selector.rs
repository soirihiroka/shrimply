const MAX_OPTIONS_WITHOUT_SEARCH: usize = 5;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StringChoice {
    pub value: String,
    pub label: String,
}

pub fn searchable(choice_count: usize) -> bool {
    choice_count > MAX_OPTIONS_WITHOUT_SEARCH
}

fn contains_ignore_case(haystack: &str, needle: &str, lowered: &mut Option<String>) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        return haystack
            .as_bytes()
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle.as_bytes()));
    }
    let needle = lowered.get_or_insert_with(|| needle.to_lowercase());
    haystack.to_lowercase().contains(needle.as_str())
}

pub fn matches_query(label: &str, query: &str) -> bool {
    contains_ignore_case(label, query.trim(), &mut None)
}

pub fn ranked_matching_indices(
    labels: &[String],
    keyword_groups: &[String],
    query: &str,
) -> Vec<usize> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return (0..labels.len()).collect();
    }
    let mut lowered = None;
    let mut primary = Vec::new();
    let mut secondary = Vec::new();
    for (index, label) in labels.iter().enumerate() {
        if contains_ignore_case(label, trimmed, &mut lowered) {
            primary.push(index);
        } else if contains_ignore_case(
            keyword_groups.get(index).map_or("", String::as_str),
            trimmed,
            &mut lowered,
        ) {
            secondary.push(index);
        }
    }
    primary.extend(secondary);
    primary
}
