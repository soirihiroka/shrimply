export function clamp(value: number, min: number, max: number) {
  return min <= max ? Math.min(max, Math.max(min, value)) : Math.min(min, Math.max(max, value));
}

export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className?: string,
  attrs?: Record<string, string | number | boolean | undefined>,
  ...children: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) {
      if (v === undefined || v === false) continue;
      if (k === "text") node.textContent = String(v);
      else if (k === "html") node.innerHTML = String(v);
      else if (k === "tabIndex") node.tabIndex = Number(v);
      else if (k in node && !k.includes("-")) (node as Record<string, unknown>)[k] = v;
      else node.setAttribute(k, v === true ? "" : String(v));
    }
  }
  if (children.length) node.append(...children);
  return node;
}
