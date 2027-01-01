import { tr } from "./messages";
import { el } from "./dom";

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
  const label = el("span", "ebi-result-key", { text: key ?? "", "data-inspector-text": true });
  if (value.kind === "table") {
    const view = resultTable(value);
    if (key !== undefined) view.prepend(label);
    return view;
  }
  if (value.kind === "scalar") {
    const text = el(
      "span",
      undefined,
      undefined,
      el("span", undefined, {
        "data-inspector-text": true,
        text: value.tone === "string" ? JSON.stringify(value.text) : value.text,
      }),
    );
    text.dataset.tone = value.tone;
    if (value.tone === "color" && /^#[\da-f]{6}(?:[\da-f]{2})?$/i.test(value.text)) {
      const swatch = el("span", "ebi-result-swatch", { "aria-hidden": "true" });
      swatch.style.backgroundColor = value.text;
      text.prepend(swatch);
    }
    return el("div", "ebi-result-row", undefined, ...(key !== undefined ? [label, text] : [text]));
  }

  const summary = el(
    "summary",
    undefined,
    undefined,
    ...(key !== undefined ? [label] : []),
    el("span", undefined, { "data-inspector-text": true, text: value.label }),
  );
  const tree = el("details", "ebi-result-tree", undefined, summary);
  tree.dataset.resultPath = path;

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
  const branch = el("div", "ebi-result-branch");
  for (const [key, item] of value.entries) {
    branch.append(valueRow(item, expanded, key, path + "/" + JSON.stringify(key)));
  }
  if (value.omitted) {
    branch.append(el("div", "ebi-result-note", { "data-inspector-text": true, text: `${value.omitted} more` }));
  }
  return branch;
}

function resultTable(value: Extract<ResultValue, { kind: "table" }>) {
  const table = el("table");
  const header = table.createTHead().insertRow();
  for (const [index, column] of value.columns.entries()) {
    const cell = el("th", undefined, { scope: "col", text: column });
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
  if (value.truncated || value.rows.length === 0) {
    table.createCaption().textContent = value.truncated ? tr("First {count} rows", { count: value.rows.length }) : tr("No rows");
  }
  return el("div", "ebi-result-table column-view", { tabIndex: 0, role: "region", "aria-label": tr("Result table") }, table);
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
