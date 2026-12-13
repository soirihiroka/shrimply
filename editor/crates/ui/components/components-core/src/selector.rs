const MAX_OPTIONS_WITHOUT_SEARCH: usize = 5;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StringChoice {
    pub value: String,
    pub label: String,
}

pub fn searchable(choice_count: usize) -> bool {
    choice_count > MAX_OPTIONS_WITHOUT_SEARCH
}

fn contains_lowercased(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        return haystack
            .as_bytes()
            .windows(needle_lower.len())
            .any(|window| window.eq_ignore_ascii_case(needle_lower.as_bytes()));
    }
    haystack.to_lowercase().contains(needle_lower)
}

pub fn matches_query(label: &str, query: &str) -> bool {
    let trimmed = query.trim();
    if label.is_ascii() && trimmed.is_ascii() {
        contains_lowercased(label, trimmed)
    } else {
        contains_lowercased(label, &trimmed.to_lowercase())
    }
}

pub fn ranked_matching_indices(
    labels: &[String],
    keyword_groups: &[String],
    query: &str,
) -> Vec<usize> {
    let query_lower = query.trim().to_lowercase();
    let mut matches: Vec<_> = labels
        .iter()
        .enumerate()
        .filter_map(|(index, label)| {
            let rank = if contains_lowercased(label, &query_lower) {
                0_u8
            } else if contains_lowercased(
                keyword_groups.get(index).map_or("", String::as_str),
                &query_lower,
            ) {
                1
            } else {
                return None;
            };
            Some((rank, index))
        })
        .collect();
    matches.sort_by_key(|(rank, _)| *rank);
    matches.into_iter().map(|(_, index)| index).collect()
}
