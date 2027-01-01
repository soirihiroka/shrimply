import { basename } from "node:path";
import { createOnigScanner, createOnigString, loadWASM } from "vscode-oniguruma";
import { INITIAL, Registry, type IGrammar, type IRawGrammar } from "vscode-textmate";
import { ebiCodeTools } from "./ebi-web";

// Unlisted languages fall back to the ebi-web code highlighter. Add TextMate grammars as grammars/<language>.tmLanguage.json.
export function highlightCode(code: string, language: string): string {
  language = aliases.get(language) ?? language;
  return highlighters.get(language)?.(code) ?? highlightSource(code, language);
}

const aliases = new Map([["env", "dotenv"], [".env", "dotenv"], ["ps1", "powershell"], ["pwsh", "powershell"]]);

const grammarDirectory = import.meta.dir + "/grammars";
const definitions = await Promise.all([
  ...Array.from(new Bun.Glob("*.tmLanguage.json").scanSync(grammarDirectory), (file) =>
    [basename(file, ".tmLanguage.json"), grammarDirectory + "/" + file] as const),
  ["ebi-signature", import.meta.dir + "/../editor/crates/ebi/editors/vscode/syntaxes/ebi.tmLanguage.json"] as const,
].map(async ([language, path]) => [language, await Bun.file(path).json() as IRawGrammar] as const));
await loadWASM(await Bun.file(new URL(import.meta.resolve("vscode-oniguruma/release/onig.wasm"))).arrayBuffer());
const registry = new Registry({
  onigLib: Promise.resolve({ createOnigScanner, createOnigString }),
  loadGrammar: async (scope) => definitions.find(([, definition]) => definition.scopeName === scope)?.[1],
});
const highlighters = new Map<string, (code: string) => string>([
  ...await Promise.all(definitions.map(async ([language, { scopeName }]) => {
    const grammar = await registry.loadGrammar(scopeName);
    if (!grammar) throw new Error("Could not load syntax grammar " + scopeName);
    return [language, (code: string) => highlightGrammar(code, grammar)] as const;
  })),
  ["console", (code) => highlightTranscript(code, /^\$ (?:[^\n]*\\\n)*[^\n]*/gm, /^\$ /, (source) => highlightCode(source, "bash"))],
  ["ebi-repl", (code) => formatEbiTranscript(code)],
  ["docker-compose", (code) => highlightSource(code, "yaml", renderComposeToken)],
]);

function highlightGrammar(code: string, grammar: IGrammar) {
  let state = INITIAL;
  return code.split("\n").map((line) => {
    const { tokens, ruleStack } = grammar.tokenizeLine(line, state);
    state = ruleStack;
    return tokens.map(({ startIndex, endIndex, scopes }) => {
      const scope = scopes.findLast((scope) => /^(comment|constant|entity|keyword|operator|property|storage|string|support|variable)\./.test(scope));
      return renderToken(scope?.split(".")[0], line.slice(startIndex, endIndex));
    }).join("");
  }).join("\n");
}

function renderComposeToken(kind: string | undefined, text: string) {
  if (kind === "property") return renderToken("entity", text);
  if (kind !== "string") return renderToken(kind, text);

  const value = text.startsWith('"') || text.startsWith("'") ? "string" : undefined;
  // Consume escaped dollars and color variable names independently of their defaults.
  const substitutions = /\$\$|\$(?:\{(?=[A-Za-z_]\w*(?:\}|:?[+?-])))?([A-Za-z_]\w*)/g;
  let html = "";
  let offset = 0;
  for (const { 0: match, 1: name, index } of text.matchAll(substitutions)) {
    if (!name) continue;
    const end = index + match.length;
    html += renderToken(value, text.slice(offset, end - name.length)) + renderToken("variable", name);
    offset = end;
  }
  return html + renderToken(value, text.slice(offset));
}

function renderToken(kind: string | undefined, text: string) {
  const safe = Bun.escapeHTML(text);
  return kind && safe ? `<span class="syntax-${Bun.escapeHTML(kind)}">${safe}</span>` : safe;
}

function highlightSource(source: string, language?: string, render = renderToken) {
  return ebiCodeTools.highlight_source(source, language).map(([kind, text]) => render(kind, text)).join("");
}

function highlightTranscript(
  code: string, inputs: RegExp, prompt: RegExp, highlight: (source: string) => string, continuation = "",
) {
  let html = "";
  let offset = 0;
  for (const { 0: input, index } of code.matchAll(inputs)) {
    html += Bun.escapeHTML(code.slice(offset, index));
    const lines = input.split("\n").map((line) => {
      const prefix = line.match(prompt)?.[0] ?? "";
      return { prefix, text: line.slice(prefix.length) };
    });
    const source = lines.map(({ text }) => text).join("\n");
    html += highlight(source).split("\n").map((line, index) => {
      const prefix = lines[index]?.prefix ?? continuation;
      return prefix ? `<span class="syntax-prompt" data-prompt="${Bun.escapeHTML(prefix)}" aria-hidden="true"></span>${line}` : line;
    }).join("\n");
    offset = index + input.length;
  }
  return html + Bun.escapeHTML(code.slice(offset));
}

function formatEbiTranscript(code: string) {
  return highlightTranscript(code, /^> [^\n]*(?:\n\.\.\. [^\n]*)*/gm, /^(?:> |\.\.\. )/,
    (source) => highlightSource(ebiCodeTools.format_source(source).replace(/\n$/, "")), "... ");
}
