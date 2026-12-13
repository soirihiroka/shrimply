const MAX_OPTIONS_WITHOUT_SEARCH: usize = 5;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StringChoice {
    pub value: String,
    pub label: String,
}

pub fn searchable(choice_count: usize) -> bool {
    choice_count > MAX_OPTIONS_WITHOUT_SEARCH
}

pub fn matches_query(label: &str, query: &str) -> bool {
    label.to_lowercase().contains(&query.trim().to_lowercase())
}

pub fn ranked_matching_indices(
    labels: &[String],
    keyword_groups: &[String],
    query: &str,
) -> Vec<usize> {
    let mut matches: Vec<_> = labels
        .iter()
        .enumerate()
        .filter_map(|(index, label)| {
            let rank = if matches_query(label, query) {
                0_u8
            } else if matches_query(keyword_groups.get(index).map_or("", String::as_str), query) {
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
