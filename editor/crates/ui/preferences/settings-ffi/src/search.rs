//! Indexes settings and shortcuts and exposes navigation targets to native hosts.

use serde_json::{Value, json};
use shrimply_i18n::text;

fn terms<'a>(row: &'a Value, words: &mut Vec<&'a str>) {
    words.extend(
        ["label", "subtitle", "display", "name"]
            .into_iter()
            .filter_map(|key| row[key].as_str()),
    );
    words.extend(
        items(&row["search_keywords"])
            .iter()
            .filter_map(Value::as_str),
    );
    for key in ["choices", "actions", "rows"] {
        for child in items(&row[key]) {
            terms(child, words);
        }
    }
    for key in ["add", "details", "remove", "suffix"] {
        if row[key].is_object() {
            terms(&row[key], words);
        }
    }
}

fn matches(query: &str, context: &[&str], row: &Value) -> bool {
    let mut words = context.to_vec();
    terms(row, &mut words);
    let haystack = words.join(" ").to_lowercase();
    query.split_whitespace().all(|word| haystack.contains(word))
}

pub(super) fn register(document: &mut Value, query: &str, placeholder: &str) {
    document["search"] = json!({
        "placeholder":text(placeholder),
        "empty":text("No results found"),
        "command":{"action":"category_search"},
    });
    let mut results = Vec::new();
    let searching = !query.is_empty();
    let action = &document["header_action"];
    if searching
        && action.is_object()
        && matches(
            query,
            &[action["title"].as_str().unwrap_or_default()],
            action,
        )
        && let Some(page) = items(&document["controls"])
            .iter()
            .find(|page| !action["category"].is_string() || action["category"] == page["id"])
    {
        results.push(json!({"category":page["id"],"label":label(action),"icon":page["icon"]}));
    }
    for page in document["controls"]
        .as_array_mut()
        .expect("settings categories")
    {
        let category = page["id"].clone();
        let name = label(page).to_owned();
        let icon = page["icon"].clone();
        let searchable = searching && page["searchable"] != false;
        if searching && matches(query, &[], page) {
            results.push(json!({"category":category,"label":name,"icon":icon}));
        }
        for (section, group) in page["controls"]
            .as_array_mut()
            .expect("category groups")
            .iter_mut()
            .enumerate()
        {
            let title = label(group).to_owned();
            if searchable && !title.is_empty() && title != name && matches(query, &[&name], group) {
                results.push(json!({
                    "category":category,"label":title,"context":name,"icon":icon,"section":section
                }));
            }
            let context = if title.is_empty() || title == name {
                name.clone()
            } else {
                format!("{name} › {title}")
            };
            let group = group.as_object_mut().expect("category group");
            group.insert("category".into(), category.clone());
            let mut visit = |row: &mut Value, index: Option<usize>| {
                let fields = row.as_object_mut().expect("settings row");
                fields.entry("category").or_insert_with(|| category.clone());
                if searchable
                    && row["searchable"] != false
                    && !label(row).is_empty()
                    && matches(query, &[&name, &title], row)
                {
                    results.push(json!({
                        "category":category,"label":label(row),"context":context,"icon":icon,
                        "section":section,"row":index
                    }));
                }
            };
            if let Some(action) = group.get_mut("header_action") {
                visit(action, None);
            }
            if let Some(rows) = group.get_mut("controls").and_then(Value::as_array_mut) {
                for (index, row) in rows.iter_mut().enumerate() {
                    visit(row, Some(index));
                }
            }
        }
    }
    document["search_results"] = json!(searching.then_some(results));
}

fn label(row: &Value) -> &str {
    row["label"].as_str().unwrap_or_default()
}

fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}
