import { createOnigScanner, createOnigString, loadWASM } from "vscode-oniguruma";
import { INITIAL, Registry, type IGrammar, type IRawGrammar } from "vscode-textmate";
import { highlightSource } from "./ebi-web";

export const shellLanguages = ["bash", "sh", "shell", "zsh", "console"];

function renderToken(kind: string | undefined, text: string) {
  const safe = Bun.escapeHTML(text);
  return kind && safe ? `<span class="syntax-${kind}">${safe}</span>` : safe;
}

export function highlightCode(code: string, language: string) {
  const grammar = grammars.get(language);
  if (grammar) return highlightGrammar(code, grammar);

  const consoleLines = language === "console" ? code.split("\n") : undefined;
  const source = consoleLines ? code.replace(/^\$ /gm, "") : code;
  const html = highlightSource(source, consoleLines ? "bash" : language)
    .map(([kind, text]) => renderToken(kind, text)).join("");
  if (!consoleLines) return html;
  return html.split("\n").map((line, index) => consoleLines[index]?.startsWith("$ ")
    ? '<span class="syntax-prompt" aria-hidden="true"></span>' + line
    : line).join("\n");
}

const definitions = new Map<string, IRawGrammar>([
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
export const grammarLanguages = [...grammars.keys()];

function highlightGrammar(code: string, grammar: IGrammar) {
  let state = INITIAL;
  return code.split("\n").map((line) => {
    const { tokens, ruleStack } = grammar.tokenizeLine(line, state);
    state = ruleStack;
    return tokens.map(({ startIndex, endIndex, scopes }) => {
      const scope = scopes.findLast((scope) => /^(comment|constant|entity|keyword|storage|string|support)\./.test(scope));
      return renderToken(scope?.split(".")[0], line.slice(startIndex, endIndex));
    }).join("");
  }).join("\n");
}
