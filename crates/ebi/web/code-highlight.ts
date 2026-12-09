export type EbiCodeTools = {
  format_source(source: string): string;
  highlight_source(source: string, language?: string): [kind: string, text: string][];
};

function escapeHTML(text: string) {
  return text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;").replaceAll("'", "&#39;");
}

export function renderToken(kind: string | undefined, text: string) {
  const safe = escapeHTML(text);
  return kind && safe ? `<span class="syntax-${kind}">${safe}</span>` : safe;
}

export function highlightSource(tools: EbiCodeTools, source: string, language?: string, render = renderToken) {
  return tools.highlight_source(source, language).map(([kind, text]) => render(kind, text)).join("");
}

export function highlightTranscript(
  code: string, inputs: RegExp, prompt: RegExp, highlight: (source: string) => string, continuation = "",
) {
  let html = "";
  let offset = 0;
  for (const { 0: input, index } of code.matchAll(inputs)) {
    html += escapeHTML(code.slice(offset, index));
    const lines = input.split("\n").map((line) => {
      const prefix = line.match(prompt)?.[0] ?? "";
      return { prefix, text: line.slice(prefix.length) };
    });
    const source = lines.map(({ text }) => text).join("\n");
    html += highlight(source).split("\n").map((line, index) => {
      const prefix = lines[index]?.prefix ?? continuation;
      return prefix ? `<span class="syntax-prompt" data-prompt="${escapeHTML(prefix)}" aria-hidden="true"></span>${line}` : line;
    }).join("\n");
    offset = index + input.length;
  }
  return html + escapeHTML(code.slice(offset));
}

export function formatEbiTranscript(tools: EbiCodeTools, code: string) {
  return highlightTranscript(code, /^> [^\n]*(?:\n\.\.\. [^\n]*)*/gm, /^(?:> |\.\.\. )/,
    (source) => highlightSource(tools, tools.format_source(source).replace(/\n$/, "")), "... ");
}
