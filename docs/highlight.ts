import { createOnigScanner, createOnigString, loadWASM } from "vscode-oniguruma";
import { INITIAL, Registry, type IGrammar, type IRawGrammar } from "vscode-textmate";
import { formatEbiTranscript, highlightSource, highlightTranscript, renderToken } from "../editor/crates/ebi/web/code-highlight";
import { ebiCodeTools } from "./ebi-web";

export function highlightCode(code: string, language: string) {
  if (language === "env" || language === ".env") language = "dotenv";
  const grammar = grammars.get(language);
  if (grammar) return highlightGrammar(code, grammar);
  if (language === "console") {
    return highlightTranscript(code, /^\$ (?:[^\n]*\\\n)*[^\n]*/gm, /^\$ /, (source) => highlightCode(source, "bash"));
  }
  if (language === "ebi-repl") return formatEbiTranscript(ebiCodeTools, code);
  if (language === "docker-compose") return highlightSource(ebiCodeTools, code, "yaml", renderComposeToken);
  return highlightSource(ebiCodeTools, code, language);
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

const definitions = new Map<string, IRawGrammar>([
  ["dotenv", await Bun.file(import.meta.dir + "/dotenv.tmLanguage.json").json()],
  ["ebi-signature", await Bun.file(import.meta.dir + "/../editor/crates/ebi/editors/vscode/syntaxes/ebi.tmLanguage.json").json()],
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
