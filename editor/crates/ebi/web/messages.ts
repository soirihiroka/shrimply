export type Messages = Record<string, string>;

// The docs renderer embeds only the current language. Standalone widgets use English.
const element = typeof document !== "undefined" && document.getElementById("ebi-messages");
export const messages: Messages = element ? JSON.parse(element.textContent!) : {};

export function tr(key: string, values?: Record<string, string | number>) {
  const text = messages[key] ?? key;
  return values ? text.replace(/\{(\w+)\}/g, (_, name) => String(values[name])) : text;
}

export function markupText(table: Messages, key: string) {
  return (table[key] ?? key).replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll('"', "&quot;");
}
