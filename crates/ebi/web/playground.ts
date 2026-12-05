import { connectEditor, type EditorModel } from "./editor";
import { playgroundMarkup, previewHeight, previewWidth } from "./playground-markup";
import { bindCodeCopy } from "./code-copy";
import { defaultFrameRate, describe, displayFrameRate, mountPreview, type Evaluation, type Player } from "./preview";
import { showResult, type ResultValue } from "./result-inspector";
import { reflectionFields, type ReflectedInput } from "./reflection";
import { inspectorTextLayer } from "./inspector-gpu";

type Evaluator = {
  evaluate(source: string, overrides: string): Promise<Evaluation>;
  free(): void;
};
type EbiWeb = {
  default(options: { module_or_path: Response }): Promise<unknown>;
  load_default_fonts(): Promise<void>;
  configure_video_worker(url: string): void;
  CodeEditor: new (source: string) => EditorModel;
  Evaluator: new (width: number, height: number, frameRate: number, captureResult: boolean) => Evaluator;
  Player: { create(canvas: HTMLCanvasElement, loadDefaultFonts: boolean): Promise<Player> };
};
type Metadata = { result: ResultValue | null; inputs: ReflectedInput[] };
type Example = {
  root: HTMLElement;
  source: string;
  model?: EditorModel;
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
    if (base.protocol !== "file:") {
      ebi.configure_video_worker(new URL("./pkg/ika-video-worker.js", base).href);
    }
    return ebi;
  })().catch((error) => {
    loading = undefined;
    throw error;
  });
  return loading;
}

let fonts: Promise<void> | undefined;

function setupExample(
  example: Example,
  ebi: EbiWeb,
  frameRate: Promise<number>,
  getFonts: () => Promise<void>,
  preview: ReturnType<typeof mountPreview> | undefined,
  createInspector: ((canvas: HTMLCanvasElement) => Promise<Player>) | undefined,
  signal: AbortSignal,
) {
  const { root, source } = example;
  const editor = root.querySelector<HTMLCanvasElement>(".ebi-editor canvas")!;
  const menu = root.querySelector<HTMLElement>(".ebi-completions")!;
  const status = root.querySelector<HTMLOutputElement>(".ebi-evaluation-status")!;
  const result = root.querySelector<HTMLElement>(".ebi-result");
  const paintInspector = result && createInspector
    ? inspectorTextLayer(result, createInspector, getFonts, signal)
    : undefined;
  const model = new ebi.CodeEditor(source);
  example.model = model;
  const fallback = root.querySelector<HTMLElement>(".ebi-editor-fallback");
  const hadFocus = fallback === document.activeElement;
  const scroll = root.querySelector<HTMLElement>(".ebi-editor-scroll")!;
  const scrollTop = fallback?.scrollTop ?? 0;
  const scrollLeft = fallback?.scrollLeft ?? 0;
  if (fallback) fallback.hidden = true;
  scroll.hidden = false;
  const reflection = reflectionFields(root.querySelector(".ebi-reflection")!, signal, schedule);
  let evaluator: Evaluator | undefined;
  let previousSource = model.source;
  let revision = 0;
  let pending = true;
  let timer = 0;
  let evaluating: Promise<void> | undefined;
  let shown: Evaluation | undefined;

  const showSourceError = connectEditor(editor, menu, model, signal, schedule);
  scroll.scrollTo(scrollLeft, scrollTop);
  editor.inert = false;
  if (hadFocus) editor.focus({ preventScroll: true });

  async function evaluate(request: number, source: string, edits: Map<string, string>) {
    const loaded: { evaluation?: Evaluation } = {};
    try {
      const rate = preview ? (await Promise.all([frameRate, getFonts()]))[0] : defaultFrameRate;
      if (signal.aborted || revision !== request) return;
      evaluator ??= new ebi.Evaluator(previewWidth, previewHeight, rate, !!result);
      const engine = evaluator;
      async function load(values: Map<string, string>): Promise<Metadata> {
        loaded.evaluation?.free();
        loaded.evaluation = undefined;
        const overrides = reflection.encode(values);
        try {
          loaded.evaluation = await engine.evaluate(source, overrides);
        } catch (error) {
          if (preview || !/no (?:system )?font is available|no usable font family/.test(describe(error))) throw error;
          await getFonts();
          if (signal.aborted || revision !== request) throw error;
          loaded.evaluation = await engine.evaluate(source, overrides);
        }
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
      if (result) showResult(result, metadata.result);
      paintInspector?.(metadata.result?.kind === "tree");
      showSourceError();
      status.textContent = "";
      if (preview) {
        preview.show(loaded.evaluation!);
        shown?.free();
        shown = loaded.evaluation;
        loaded.evaluation = undefined;
      }
    } catch (error) {
      if (signal.aborted || revision !== request) return;
      preview?.stopLoading();
      if (result) showResult(result, null);
      paintInspector?.(false);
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
    shown?.free();
    void Promise.resolve(evaluating).finally(() => evaluator?.free());
  }, { once: true });
  return runPending;
}

async function mountAll(
  examples: Example[],
  base: URL,
  signal: AbortSignal,
) {
  if (examples.length === 0) return;
  const slots = examples.map((example) => ({
    example,
    preview: example.root.querySelector<HTMLElement>(".ebi-preview-slot"),
  }));
  const hasGpu = "gpu" in navigator && !!navigator.gpu;
  const frameRate = hasGpu && slots.some(({ preview }) => preview)
    ? displayFrameRate(signal)
    : Promise.resolve(defaultFrameRate);
  const ebi = await runtime(base);
  if (signal.aborted) return;
  const getFonts = () => fonts ??= ebi.load_default_fonts().catch(() => { fonts = undefined; });
  const createPlayer = (canvas: HTMLCanvasElement) => ebi.Player.create(canvas, false);
  const starts = new Map<Element, () => void>();
  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      starts.get(entry.target)?.();
      starts.delete(entry.target);
      observer.unobserve(entry.target);
    }
  }, { rootMargin: "160px 0px" });
  signal.addEventListener("abort", () => observer.disconnect(), { once: true });
  for (const { example, preview: slot } of slots) {
    starts.set(example.root, () => {
      const preview = slot ? mountPreview(slot, async (canvas) => {
        if (!hasGpu) throw new Error("This preview needs a browser with WebGPU enabled.");
        return createPlayer(canvas);
      }, frameRate, signal) : undefined;
      setupExample(example, ebi, frameRate, getFonts, preview,
        hasGpu ? createPlayer : undefined, signal)();
    });
    observer.observe(example.root);
  }
}

export function mountPlaygrounds(page: HTMLElement, base: URL, signal: AbortSignal) {
  const examples = [...page.querySelectorAll<HTMLElement>(".ebi-widget")].map((root): Example => {
    const source = root.querySelector(".ebi-editor-fallback code")!.textContent;
    const example: Example = { root, source };
    const copy = root.querySelector<HTMLElement>(".copy-code")!;
    bindCodeCopy(copy, () => example.model?.source ?? source, signal);
    return example;
  });
  void mountAll(examples, base, signal).catch((error) => {
    if (signal.aborted) return;
    for (const { root } of examples) {
      root.querySelector(".ebi-spinner")?.setAttribute("hidden", "");
      root.querySelector(".ebi-evaluation-status")!.textContent = describe(error);
    }
  });
}

async function standalonePlayer(root: HTMLElement, base: URL) {
  try {
    const example = await fetch("./hello.ebi");
    if (!example.ok) throw new Error("Could not load the Ebi example");
    const source = await example.text();
    root.innerHTML = playgroundMarkup(source, "animation");
    await mountAll([{ root, source }], base, new AbortController().signal);
  } catch (error) {
    root.textContent = describe(error);
  }
}
const standalone = document.querySelector<HTMLElement>("#standalone");
if (standalone) void standalonePlayer(standalone, new URL((document.currentScript as HTMLScriptElement).src));
