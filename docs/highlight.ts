import { createOnigScanner, createOnigString, loadWASM } from "vscode-oniguruma";
import { INITIAL, Registry, type IGrammar, type IRawGrammar } from "vscode-textmate";
import { highlightSource } from "./ebi-web";

function renderToken(kind: string | undefined, text: string) {
  const safe = Bun.escapeHTML(text);
  return kind && safe ? `<span class="syntax-${kind}">${safe}</span>` : safe;
}

export function highlightCode(code: string, language: string) {
  if (language === "env" || language === ".env") language = "dotenv";
  const grammar = grammars.get(language);
  if (grammar) return highlightGrammar(code, grammar);
  if (language === "console") return highlightTranscript(code, "bash", /^\$ (?:[^\n]*\\\n)*[^\n]*/gm, /^\$ /);
  if (language === "ebi-repl") return highlightTranscript(code, "ebi", /^> [^\n]*(?:\n\.\.\. [^\n]*)*/gm, /^(?:> |\.\.\. )/);

  return highlightSource(code, language).map(([kind, text]) => renderToken(kind, text)).join("");
}

function highlightTranscript(code: string, language: string, inputs: RegExp, prompt: RegExp) {
  let html = "";
  let offset = 0;
  for (const { 0: input, index } of code.matchAll(inputs)) {
    html += Bun.escapeHTML(code.slice(offset, index));
    const lines = input.split("\n").map((line) => {
      const prefix = line.match(prompt)?.[0] ?? "";
      return { prefix, text: line.slice(prefix.length) };
    });
    const source = lines.map(({ text }) => text).join("\n");
    html += highlightCode(source, language).split("\n").map((line, index) => {
      const { prefix } = lines[index];
      return prefix ? `<span class="syntax-prompt" data-prompt="${Bun.escapeHTML(prefix)}" aria-hidden="true"></span>${line}` : line;
    }).join("\n");
    offset = index + input.length;
  }
  return html + Bun.escapeHTML(code.slice(offset));
}

const definitions = new Map<string, IRawGrammar>([
  ["dotenv", await Bun.file(import.meta.dir + "/dotenv.tmLanguage.json").json()],
  ["ebi-signature", await Bun.file(import.meta.dir + "/../crates/ebi/editors/vscode/syntaxes/ebi.tmLanguage.json").json()],
  ["lua", await Bun.file(import.meta.dir + "/lua.tmLanguage.json").json()],
]);
await loadWASM(await Bun.file(new URL(import.meta.resolve("vscode-oniguruma/release/onig.wasm"))).arrayBuffer());
const registry = new Registry({
  onigLib: Promise.resolve({ createOnigScanner, createOnigString }),
  loadGrammar: async (scope) => [...definitions.values()].find((definition) => definition.scopeName === scope),
});
const grammars = new Map(await Promise.all(Array.from(definitions, async ([language, { scopeName }]) => {
  const grammar = await registry.loadGrammar(scopeName);
  if (!grammar) throw new Error("Could not load syntax grammar " + scopeName);
  return [language, grammar] as const;
})));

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
