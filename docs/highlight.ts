import { createOnigScanner, createOnigString, loadWASM } from "vscode-oniguruma";
import { INITIAL, Registry } from "vscode-textmate";
import { highlightSource } from "./ebi-web";

export const shellLanguages = ["bash", "sh", "shell", "zsh", "console"];

export function highlightCode(code: string, language: string) {
  const consoleLines = language === "console" ? code.split("\n") : undefined;
  const source = consoleLines ? code.replace(/^\$ /gm, "") : code;
  const html = highlightSource(source, consoleLines ? "bash" : language).map(([kind, text]) => {
    const safe = Bun.escapeHTML(text);
    return kind ? `<span class="syntax-${kind}">${safe}</span>` : safe;
  }).join("");
  if (!consoleLines) return html;
  return html.split("\n").map((line, index) => consoleLines[index]?.startsWith("$ ")
    ? '<span class="syntax-prompt" aria-hidden="true"></span>' + line
    : line).join("\n");
}

const definition = await Bun.file(
  import.meta.dir + "/../crates/ebi/editors/vscode/syntaxes/ebi.tmLanguage.json",
).json();
await loadWASM(await Bun.file(new URL(import.meta.resolve("vscode-oniguruma/release/onig.wasm"))).arrayBuffer());
const registry = new Registry({
  onigLib: Promise.resolve({ createOnigScanner, createOnigString }),
  loadGrammar: async (scope) => scope === definition.scopeName ? definition : null,
});
const grammar = await registry.loadGrammar(definition.scopeName);
if (!grammar) throw new Error("Could not load the Ebi syntax grammar");

export function highlightSignature(code: string) {
  let state = INITIAL;
  return code.split("\n").map((line) => {
    const { tokens, ruleStack } = grammar!.tokenizeLine(line, state);
    state = ruleStack;
    return tokens.map(({ startIndex, endIndex, scopes }) => {
      const text = Bun.escapeHTML(line.slice(startIndex, endIndex));
      const scope = scopes.findLast((scope) => /^(comment|constant|entity|keyword|storage|string|support)\./.test(scope));
      return scope && text ? `<span class="syntax-${scope.split(".")[0]}">${text}</span>` : text;
    }).join("");
  }).join("\n");
}
