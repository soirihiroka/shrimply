import { connectEditor, type EditorModel } from "./editor";
import { playgroundMarkup, previewHeight, previewWidth } from "./playground-markup";
import { copyCode } from "./code-copy";
import { defaultFrameRate, describe, displayFrameRate, sharedPreview, type Evaluation, type Player } from "./preview";
import { showResult, type ResultValue } from "./result-inspector";

type Evaluator = {
  evaluate(source: string, overrides: string): Promise<Evaluation>;
  free(): void;
};
type EbiWeb = {
  default(options: { module_or_path: Response }): Promise<unknown>;
  load_default_fonts(): Promise<void>;
  CodeEditor: new (source: string) => EditorModel;
  Evaluator: new (width: number, height: number, frameRate: number) => Evaluator;
  Player: { create(canvas: HTMLCanvasElement, loadDefaultFonts: boolean): Promise<Player> };
};
type ReflectedInput = { key: string; label: string; type: string; default: string | null };
type Metadata = { visible: boolean; result: ResultValue | null; inputs: ReflectedInput[] };
type Example = {
  root: HTMLElement;
  source: string;
  fallback?: HTMLElement;
  slot: HTMLElement;
  toggle: HTMLButtonElement;
  evaluation?: Evaluation;
};

async function loadRuntime(base: URL): Promise<[EbiWeb, Response]> {
  if (base.protocol !== "file:") {
    return Promise.all([
      import(/* @vite-ignore */ new URL("./pkg/ebi_web.js", base).href) as Promise<EbiWeb>,
      fetch(new URL("./pkg/ebi_web_bg.wasm.gz", base)),
    ]);
  }
  const script = document.createElement("script");
  script.src = new URL("./pkg/ebi_web_local.js", base).href;
  await new Promise<void>((resolve, reject) => {
    script.onload = () => resolve();
    script.onerror = () => reject(new Error("Could not load the local Ebi runtime"));
    document.head.append(script);
  });
  script.remove();
  const globals = window as Window & { ebiLocal?: EbiWeb & { gzip: string } };
  const { gzip, ...ebi } = globals.ebiLocal!;
  delete globals.ebiLocal;
  return [ebi, new Response(Uint8Array.from(atob(gzip), (character) => character.charCodeAt(0)))];
}

let loading: Promise<EbiWeb> | undefined;
function runtime(base: URL) {
  loading ??= (async () => {
    const [ebi, wasm] = await loadRuntime(base);
    if (!wasm.ok || !wasm.body) throw new Error("Could not load the Ebi WebAssembly runtime");
    await ebi.default({
      module_or_path: new Response(wasm.body.pipeThrough(new DecompressionStream("gzip")), {
        headers: { "Content-Type": "application/wasm" },
      }),
    });
    return ebi;
  })().catch((error) => {
    loading = undefined;
    throw error;
  });
  return loading;
}

let fonts: Promise<void> | undefined;

function reflectionFields(section: HTMLElement, signal: AbortSignal, onChange: () => void) {
  const rows = section.querySelector("div")!;
  const fields = new Map<string, { type: string; row: HTMLLabelElement; title: HTMLElement; input: HTMLInputElement }>();

  function update(inputs: ReflectedInput[], edits: Map<string, string>) {
    const keys = new Set(inputs.map(({ key }) => key));
    for (const [key, field] of fields) {
      if (!keys.has(key)) {
        field.row.remove();
        fields.delete(key);
      }
    }
    for (const [index, schema] of inputs.entries()) {
      let field = fields.get(schema.key);
      if (!field) {
        const row = document.createElement("label");
        const title = document.createElement("span");
        const input = document.createElement("input");
        input.type = "text";
        input.spellcheck = false;
        input.autocomplete = "off";
        input.addEventListener("input", onChange, { signal });
        row.append(title, input);
        field = { type: schema.type, row, title, input };
        fields.set(schema.key, field);
      }
      field.type = schema.type;
      field.title.textContent = schema.label;
      field.input.title = `${schema.type} · ${schema.key}`;
      field.input.placeholder = schema.default ?? schema.type;
      const value = edits.get(schema.key) ?? "";
      if (field.input.value !== value) field.input.value = value;
      if (rows.children[index] !== field.row) rows.insertBefore(field.row, rows.children[index] ?? null);
    }
    section.hidden = inputs.length === 0;
  }

  function read() {
    const edits = new Map<string, string>();
    for (const [key, { input }] of fields) {
      if (input.value.trim()) edits.set(key, input.value);
    }
    return edits;
  }

  function compatible(inputs: ReflectedInput[], edits: Map<string, string>) {
    return new Map(inputs.flatMap(({ key, type }) => {
      const value = edits.get(key);
      return value !== undefined && fields.get(key)?.type === type ? [[key, value] as const] : [];
    }));
  }

  return { update, read, compatible };
}

function overridesJson(edits: Map<string, string>) {
  return "{" + [...edits].map(([key, json]) => {
    try {
      JSON.parse(json);
    } catch {
      throw Object.assign(new Error(`${key} requires a JSON value`), { code: "InvalidOverride" });
    }
    // Keep the literal intact so values wider than a JS number arrive exactly.
    return JSON.stringify(key) + ":" + json;
  }).join(",") + "}";
}

function setupExample(
  example: Example,
  ebi: EbiWeb,
  environment: Promise<number>,
  updatePreview: () => void,
  signal: AbortSignal,
) {
  const { root, source, fallback, toggle } = example;
  const editor = root.querySelector<HTMLCanvasElement>(".ebi-editor canvas")!;
  const menu = root.querySelector<HTMLElement>(".ebi-completions")!;
  const controls = toggle.parentElement!;
  const status = root.querySelector<HTMLOutputElement>(".ebi-evaluation-status")!;
  const result = root.querySelector<HTMLElement>(".ebi-result")!;
  const model = new ebi.CodeEditor(source);
  const reflection = reflectionFields(root.querySelector(".ebi-reflection")!, signal, schedule);
  let evaluator: Evaluator | undefined;
  let previousSource = model.source;
  let revision = 0;
  let pending = true;
  let timer = 0;
  let evaluating: Promise<void> | undefined;

  const showSourceError = connectEditor(editor, menu, model, signal, schedule);
  editor.inert = false;
  if (fallback) {
    editor.closest(".ebi-editor")!.append(copyCode(() => model.source, signal));
    fallback.setAttribute("data-ebi-mounted", "");
  }
  root.hidden = false;

  async function evaluate(request: number, source: string, edits: Map<string, string>) {
    const loaded: { evaluation?: Evaluation } = {};
    try {
      const frameRate = await environment;
      if (signal.aborted || revision !== request) return;
      evaluator ??= new ebi.Evaluator(previewWidth, previewHeight, frameRate);
      const engine = evaluator;
      async function load(values: Map<string, string>): Promise<Metadata> {
        loaded.evaluation?.free();
        loaded.evaluation = undefined;
        loaded.evaluation = await engine.evaluate(source, overridesJson(values));
        return JSON.parse(loaded.evaluation.metadata);
      }
      let metadata: Metadata;
      try {
        metadata = await load(edits);
      } catch (error) {
        if (source === previousSource || edits.size === 0 ||
            !(error instanceof Error && "code" in error &&
              (error.code === "S302" || error.code === "InvalidOverride"))) throw error;
        if (signal.aborted || revision !== request) return;
        // A source edit can remove an input or give its key a different type.
        metadata = await load(new Map());
        const retained = reflection.compatible(metadata.inputs, edits);
        if (retained.size === edits.size) throw error;
        edits = retained;
        if (signal.aborted || revision !== request) return;
        reflection.update(metadata.inputs, edits);
        if (edits.size) metadata = await load(edits);
      }
      if (signal.aborted || revision !== request) return;
      previousSource = source;
      reflection.update(metadata.inputs, edits);
      showResult(result, metadata.result);
      showSourceError();
      status.textContent = "";
      toggle.hidden = controls.hidden = !metadata.visible;
      const previous = example.evaluation;
      example.evaluation = metadata.visible ? loaded.evaluation : undefined;
      if (metadata.visible) loaded.evaluation = undefined;
      updatePreview();
      previous?.free();
    } catch (error) {
      if (signal.aborted || revision !== request) return;
      showResult(result, null);
      const range = error instanceof Error && "range" in error ? error.range : undefined;
      if (Array.isArray(range) && range.length === 2) {
        showSourceError({ range: [range[0], range[1]], message: describe(error) });
      } else {
        showSourceError();
      }
      status.textContent = describe(error);
    } finally {
      loaded.evaluation?.free();
    }
  }

  function runPending() {
    if (evaluating || !pending || signal.aborted) return;
    pending = false;
    evaluating = evaluate(revision, model.source, reflection.read()).finally(() => {
      evaluating = undefined;
      runPending();
    });
  }

  function schedule() {
    revision++;
    pending = false;
    clearTimeout(timer);
    timer = window.setTimeout(() => {
      pending = true;
      runPending();
    }, 200);
  }

  signal.addEventListener("abort", () => {
    clearTimeout(timer);
    model.free();
    example.evaluation?.free();
    void Promise.resolve(evaluating).finally(() => evaluator?.free());
  }, { once: true });
  runPending();
}

async function mountAll(
  inputs: { root: HTMLElement; source: string; fallback?: HTMLElement }[],
  base: URL,
  signal: AbortSignal,
) {
  if (inputs.length === 0) return;
  const ebi = await runtime(base);
  if (signal.aborted) return;
  const hasGpu = "gpu" in navigator && !!navigator.gpu;
  const frameRate = hasGpu ? await displayFrameRate(signal) : defaultFrameRate;
  if (signal.aborted) return;
  fonts ??= ebi.load_default_fonts().catch(() => { fonts = undefined; });
  const environment = fonts.then(() => frameRate);
  const preview = sharedPreview(async (canvas) => {
    if (!hasGpu) throw new Error("WebGPU is required to render this preview.");
    return ebi.Player.create(canvas, false);
  }, frameRate, signal);
  const examples: Example[] = inputs.map((input) => ({
    ...input,
    slot: input.root.querySelector(".ebi-preview-slot")!,
    toggle: input.root.querySelector(".ebi-preview-toggle")!,
  }));
  let selected = examples.find(({ root }) => root.hasAttribute("data-preview-open"));

  function updatePreview() {
    preview(selected?.evaluation ? selected.slot : undefined, selected?.evaluation);
    for (const example of examples) {
      example.toggle.setAttribute("aria-pressed", String(example === selected && !!example.evaluation));
    }
  }

  for (const example of examples) {
    setupExample(example, ebi, environment, updatePreview, signal);
    example.toggle.addEventListener("click", () => {
      selected = selected === example ? undefined : example;
      updatePreview();
      if (selected?.evaluation) selected.slot.scrollIntoView({ block: "nearest" });
    }, { signal });
  }
}

export function mountPlaygrounds(page: HTMLElement, base: URL, signal: AbortSignal) {
  const examples = [...page.querySelectorAll<HTMLElement>(".ebi-example")].map((example) => {
    const fallback = example.previousElementSibling!.querySelector("code")!;
    return { root: example.querySelector<HTMLElement>(".ebi-widget")!, source: fallback.textContent, fallback };
  });
  void mountAll(examples, base, signal).catch((error) => {
    if (signal.aborted) return;
    const status = document.createElement("p");
    status.setAttribute("role", "status");
    status.textContent = describe(error);
    examples[0]?.root.parentElement?.append(status);
  });
}

async function standalonePlayer(root: HTMLElement, base: URL) {
  try {
    const example = await fetch("./hello.ebi");
    if (!example.ok) throw new Error("Could not load the Ebi example");
    const source = await example.text();
    root.innerHTML = playgroundMarkup(source);
    root.setAttribute("data-preview-open", "");
    await mountAll([{ root, source }], base, new AbortController().signal);
  } catch (error) {
    root.textContent = describe(error);
  }
}
const standalone = document.querySelector<HTMLElement>("#standalone");
if (standalone) void standalonePlayer(standalone, new URL((document.currentScript as HTMLScriptElement).src));
