export type ResultValue =
  | { kind: "scalar"; text: string; tone: string }
  | { kind: "tree"; label: string; entries: [string, ResultValue][]; omitted: number }
  | { kind: "table"; columns: string[]; rows: ResultValue[][]; truncated: boolean };

function valueRow(
  value: ResultValue,
  expanded: Set<string>,
  key?: string,
  path = "",
): HTMLElement {
  const label = document.createElement("span");
  label.className = "ebi-result-key";
  label.textContent = key ?? "";
  label.setAttribute("data-inspector-text", "");
  if (value.kind === "table") {
    const view = resultTable(value);
    if (key !== undefined) view.prepend(label);
    return view;
  }
  if (value.kind === "scalar") {
    const row = document.createElement("div");
    row.className = "ebi-result-row";
    const text = document.createElement("span");
    text.dataset.tone = value.tone;
    const labelText = document.createElement("span");
    labelText.setAttribute("data-inspector-text", "");
    labelText.textContent = value.tone === "string" ? JSON.stringify(value.text) : value.text;
    text.append(labelText);
    if (value.tone === "color" && /^#[\da-f]{6}(?:[\da-f]{2})?$/i.test(value.text)) {
      const swatch = document.createElement("span");
      swatch.className = "ebi-result-swatch";
      swatch.style.backgroundColor = value.text;
      swatch.setAttribute("aria-hidden", "true");
      text.prepend(swatch);
    }
    if (key !== undefined) row.append(label);
    row.append(text);
    return row;
  }

  const tree = document.createElement("details");
  tree.className = "ebi-result-tree";
  tree.dataset.resultPath = path;
  const summary = document.createElement("summary");
  const type = document.createElement("span");
  type.setAttribute("data-inspector-text", "");
  type.textContent = value.label;
  if (key !== undefined) summary.append(label);
  summary.append(type);
  tree.append(summary);

  const populate = () => tree.append(valueBranch(value, expanded, path));
  if (expanded.has(path)) {
    tree.open = true;
    populate();
  } else {
    tree.addEventListener("toggle", populate, { once: true });
  }
  return tree;
}

function valueBranch(value: Extract<ResultValue, { kind: "tree" }>, expanded: Set<string>, path: string) {
  const branch = document.createElement("div");
  branch.className = "ebi-result-branch";
  for (const [key, item] of value.entries) {
    branch.append(valueRow(item, expanded, key, path + "/" + JSON.stringify(key)));
  }
  if (value.omitted) {
    const more = document.createElement("div");
    more.className = "ebi-result-note";
    more.setAttribute("data-inspector-text", "");
    more.textContent = `${value.omitted} more`;
    branch.append(more);
  }
  return branch;
}

function resultTable(value: Extract<ResultValue, { kind: "table" }>) {
  const container = document.createElement("div");
  container.className = "ebi-result-table column-view";
  container.tabIndex = 0;
  container.setAttribute("role", "region");
  container.setAttribute("aria-label", "Result table");
  const table = document.createElement("table");
  const header = table.createTHead().insertRow();
  for (const [index, column] of value.columns.entries()) {
    const cell = document.createElement("th");
    cell.scope = "col";
    cell.textContent = column;
    if (value.rows.some((row) => row[index].kind === "scalar" && row[index].tone === "number")) {
      cell.dataset.tone = "number";
    }
    header.append(cell);
  }
  const body = table.createTBody();
  for (const row of value.rows) {
    const tr = body.insertRow();
    for (const cell of row) {
      if (cell.kind !== "scalar") throw new Error("DataFrame columns must contain scalar values.");
      const td = tr.insertCell();
      td.dataset.tone = cell.tone;
      td.textContent = cell.text;
    }
  }
  container.append(table);
  if (value.truncated || value.rows.length === 0) {
    const caption = table.createCaption();
    caption.textContent = value.truncated ? `First ${value.rows.length} rows` : "No rows";
  }
  return container;
}

export function showResult(section: HTMLElement, value: ResultValue | null) {
  const content = section.querySelector(".ebi-result-content")!;
  const open = content.querySelectorAll<HTMLDetailsElement>("details[open][data-result-path]");
  const expanded = new Set([...open].map((tree) => tree.dataset.resultPath!));
  const heading = section.querySelector(".ebi-result-type")!;
  heading.textContent = value?.kind === "tree" ? value.label : "";
  if (value) {
    content.replaceChildren(value.kind === "tree" ? valueBranch(value, expanded, "") : valueRow(value, expanded));
  } else {
    content.replaceChildren();
  }
  section.hidden = value === null;
}
