//! Registers decorated settings rows and exposes their navigation targets to native hosts.

use serde_json::{Value, json};

pub(super) fn matches(query: &str, category: &str, group: &str, row: &Value) -> bool {
    if query.is_empty() {
        return true;
    }
    let text = [
        category,
        group,
        label(row),
        row["subtitle"].as_str().unwrap_or_default(),
    ]
    .into_iter()
    .chain(
        row["search_keywords"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str),
    )
    .collect::<Vec<_>>()
    .join(" ")
    .to_lowercase();
    query.split_whitespace().all(|word| text.contains(word))
}

pub(super) fn register(document: &mut Value, query: &str) {
    let mut results = Vec::new();
    let searching = !query.is_empty();
    for page in document["controls"]
        .as_array_mut()
        .expect("settings categories")
    {
        let category = page["id"].clone();
        let name = label(page).to_owned();
        let searchable = searching && page["searchable"] != false;
        if searchable && matches(query, "", "", page) {
            results.push(json!({"category":category,"label":name}));
        }
        for (section, group) in page["controls"]
            .as_array_mut()
            .expect("category groups")
            .iter_mut()
            .enumerate()
        {
            let title = label(group).to_owned();
            if searchable && !title.is_empty() && title != name && matches(query, "", "", group) {
                results.push(json!({"category":category,"label":title,"section":section}));
            }
            let Some(group) = group.as_object_mut() else {
                continue;
            };
            group.insert("category".into(), category.clone());
            let mut visit = |row: &mut Value| {
                let Some(fields) = row.as_object_mut() else {
                    return;
                };
                fields.entry("category").or_insert_with(|| category.clone());
                if searchable
                    && row["searchable"] != false
                    && !label(row).is_empty()
                    && matches(query, &name, &title, row)
                {
                    results.push(
                        json!({"category":row["category"],"label":label(row),"section":section}),
                    );
                }
            };
            if let Some(action) = group.get_mut("header_action") {
                visit(action);
            }
            if let Some(rows) = group.get_mut("controls").and_then(Value::as_array_mut) {
                rows.iter_mut().for_each(&mut visit);
            }
        }
    }
    document["search_results"] = json!(searching.then_some(results));
}

fn label(row: &Value) -> &str {
    row["label"].as_str().unwrap_or_default()
}
