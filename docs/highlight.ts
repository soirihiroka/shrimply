import { createOnigScanner, createOnigString, loadWASM } from "vscode-oniguruma";
import { INITIAL, Registry, type IGrammar, type IRawGrammar } from "vscode-textmate";
import { formatEbiTranscript, highlightSource, highlightTranscript, renderToken } from "../crates/ebi/web/code-highlight";
import { ebiCodeTools } from "./ebi-web";

export function highlightCode(code: string, language: string) {
  if (language === "env" || language === ".env") language = "dotenv";
  const grammar = grammars.get(language);
  if (grammar) return highlightGrammar(code, grammar);
  if (language === "console") {
    return highlightTranscript(code, /^\$ (?:[^\n]*\\\n)*[^\n]*/gm, /^\$ /, (source) => highlightCode(source, "bash"));
  }
  if (language === "ebi-repl") return formatEbiTranscript(ebiCodeTools, code);
  return highlightSource(ebiCodeTools, code, language);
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
