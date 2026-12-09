import { connectEditor, type EditorModel } from "./editor";
import { editorHeight, playgroundMarkup, previewHeight, previewWidth } from "./playground-markup";
import { bindCodeCopy } from "./code-copy";
import { highlightSource, type EbiCodeTools } from "./code-highlight";
import { defaultFrameRate, describe, displayFrameRate, mountPreview, type Evaluation, type Player } from "./preview";
import { showResult, type ResultValue } from "./result-inspector";
import { reflectionFields, type ReflectedInput } from "./reflection";
import { inspectorTextLayer } from "./inspector-gpu";
import type { EditorGpu } from "./editor-paint";

type Evaluator = {
  evaluate(source: string, overrides: string): Promise<Evaluation>;
  free(): void;
};
type EbiWeb = EbiCodeTools & {
  default(options: { module_or_path: Response }): Promise<unknown>;
  load_editor_font(): Promise<void>;
  configure_video_worker(url: string): void;
  CodeEditor: new (source: string) => EditorModel;
  EditorGpu: { create(canvas: HTMLCanvasElement): Promise<EditorGpu> };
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
export function loadEbiRuntime(base: URL) {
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

type PreviewHandle = ReturnType<typeof mountPreview>;

function setupExample(
  example: Example,
  ebi: EbiWeb,
  frameRate: Promise<number>,
  createInspector: ((canvas: HTMLCanvasElement) => Promise<Player>) | undefined,
  createEditorGpu: (() => Promise<EditorGpu | undefined>) | undefined,
  signal: AbortSignal,
  onInteract?: () => void,
) {
  const { root, source } = example;
  const editor = root.querySelector<HTMLCanvasElement>(".ebi-editor canvas")!;
  const menu = root.querySelector<HTMLElement>(".ebi-completions")!;
  const status = root.querySelector<HTMLOutputElement>(".ebi-evaluation-status")!;
  const result = root.querySelector<HTMLElement>(".ebi-result");
  const hasPreviewSlot = !!root.querySelector(".ebi-preview-slot");
  const paintInspector = result && createInspector
    ? inspectorTextLayer(result, createInspector, ebi.load_editor_font, signal)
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
  let preview: PreviewHandle | undefined;
  let evaluator: Evaluator | undefined;
  let previousSource = model.source;
  let revision = 0;
  let evaluatedRevision = -1;
  let pending = true;
  let timer = 0;
  let evaluating: Promise<void> | undefined;
  let shown: Evaluation | undefined;

  const showSourceError = connectEditor(editor, menu, model, signal, schedule, createEditorGpu);
  scroll.scrollTo(scrollLeft, scrollTop);
  editor.inert = false;
  if (hadFocus) editor.focus({ preventScroll: true });

  async function evaluate(request: number, source: string, edits: Map<string, string>) {
    const loaded: { evaluation?: Evaluation } = {};
    try {
      preview?.prepareAnimation();
      const rate = hasPreviewSlot ? await frameRate : defaultFrameRate;
      if (signal.aborted || revision !== request) return;
      evaluator ??= new ebi.Evaluator(previewWidth, previewHeight, rate, !!result);
      const engine = evaluator;
      async function load(values: Map<string, string>): Promise<Metadata> {
        loaded.evaluation?.free();
        loaded.evaluation = undefined;
        const overrides = reflection.encode(values);
        loaded.evaluation = await engine.evaluate(source, overrides);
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
      if (hasPreviewSlot) {
        shown?.free();
        shown = loaded.evaluation;
        loaded.evaluation = undefined;
        evaluatedRevision = request;
        if (preview && shown) preview.show(shown);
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
    if (hasPreviewSlot && !preview) onInteract?.();
    preview?.prepareAnimation();
    pending = false;
    clearTimeout(timer);
    timer = window.setTimeout(() => {
      pending = true;
      runPending();
    }, 200);
  }

  function attachPreview(next: PreviewHandle) {
    preview = next;
    if (shown && evaluatedRevision === revision && !evaluating) {
      preview.show(shown);
    } else {
      preview.prepareAnimation();
      pending = true;
      runPending();
    }
  }

  async function detachPreview() {
    const current = preview;
    preview = undefined;
    if (current) await current.dispose(true);
  }

  signal.addEventListener("abort", () => {
    clearTimeout(timer);
    model.free();
    shown?.free();
    void Promise.resolve(evaluating).finally(() => evaluator?.free());
  }, { once: true });
  return { run: runPending, attachPreview, detachPreview };
}

async function mountAll(
  examples: Example[],
  base: URL,
  signal: AbortSignal,
) {
  if (examples.length === 0) return;
  const slots = examples.map((example) => ({
    example,
    slot: example.root.querySelector<HTMLElement>(".ebi-preview-slot"),
  }));
  const previewEntries = slots.filter((entry): entry is { example: Example; slot: HTMLElement } => !!entry.slot);
  let desiredSlot: HTMLElement | undefined = previewEntries[0]?.slot;

  // Bind Preview buttons immediately so clicks work even while Wasm is still loading.
  const activateCallbacks = new Map<HTMLElement, () => void>();
  for (const { slot } of previewEntries) {
    const isInitial = slot === desiredSlot;
    slot.toggleAttribute("data-inactive", !isInitial);
    slot.toggleAttribute("data-loading", isInitial);
    slot.querySelector<HTMLButtonElement>("[data-activate-preview]")?.addEventListener("click", () => {
      desiredSlot = slot;
      const activate = activateCallbacks.get(slot);
      if (activate) {
        activate();
        return;
      }
      for (const other of previewEntries) {
        other.slot.toggleAttribute("data-inactive", other.slot !== slot);
        other.slot.toggleAttribute("data-loading", other.slot === slot);
      }
    }, { signal });
  }

  const hasGpu = "gpu" in navigator && !!navigator.gpu;
  const frameRate = hasGpu && previewEntries.length > 0
    ? displayFrameRate(signal)
    : Promise.resolve(defaultFrameRate);
  const ebi = await loadEbiRuntime(base);
  if (signal.aborted) return;
  for (const example of examples) {
    try {
      const formatted = ebi.format_source(example.source);
      if (formatted === example.source) continue;
      const fallback = example.root.querySelector(".ebi-editor-fallback code");
      if (fallback) fallback.innerHTML = highlightSource(ebi, formatted);
      example.root.querySelector<HTMLElement>(".ebi-editor")!.style
        .setProperty("--ebi-editor-height", editorHeight(formatted.split("\n").length) + "px");
      example.source = formatted;
    } catch (error) {
      // Keep invalid source editable so the evaluator can show its diagnostic.
      console.warn("Could not format an Ebi playground example", error);
    }
  }
  const createPlayer = (canvas: HTMLCanvasElement) => ebi.Player.create(canvas, false);
  let editorDevice: Promise<EditorGpu | undefined> | undefined;
  const createEditorGpu = () => editorDevice ??= ebi.EditorGpu.create(document.createElement("canvas")).then(device => {
    if (signal.aborted) {
      device.free();
      return undefined;
    }
    signal.addEventListener("abort", () => device.free(), { once: true });
    return device;
  }).catch(() => undefined);

  type SetupHandle = ReturnType<typeof setupExample>;
  const mounted = new Map<HTMLElement, SetupHandle>();
  let activeSlot: HTMLElement | undefined;
  let activeSwitch = 0;

  function ensureMounted(example: Example, onInteract?: () => void) {
    let handle = mounted.get(example.root);
    if (!handle) {
      handle = setupExample(example, ebi, frameRate, hasGpu ? createPlayer : undefined,
        hasGpu ? createEditorGpu : undefined, signal, onInteract);
      mounted.set(example.root, handle);
    }
    return handle;
  }

  async function activateSlot(entry: { example: Example; slot: HTMLElement }) {
    if (signal.aborted || activeSlot === entry.slot) return;
    const token = ++activeSwitch;
    const previousSlot = activeSlot;
    activeSlot = entry.slot;
    entry.slot.removeAttribute("data-inactive");
    entry.slot.setAttribute("data-loading", "");
    if (previousSlot) {
      const previousRoot = previousSlot.closest<HTMLElement>(".ebi-widget");
      const previousHandle = previousRoot ? mounted.get(previousRoot) : undefined;
      if (previousHandle) {
        await previousHandle.detachPreview();
      } else {
        previousSlot.removeAttribute("data-loading");
        previousSlot.setAttribute("data-inactive", "");
      }
    }
    if (signal.aborted || token !== activeSwitch) return;
    const handle = ensureMounted(entry.example, () => { void activateSlot(entry); });
    const preview = mountPreview(entry.slot, async (canvas) => {
      if (!hasGpu) throw new Error("This preview needs a browser with WebGPU enabled.");
      return createPlayer(canvas);
    }, frameRate, signal);
    handle.attachPreview(preview);
  }

  for (const entry of previewEntries) {
    activateCallbacks.set(entry.slot, () => { void activateSlot(entry); });
  }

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

  for (const { example, slot } of slots) {
    starts.set(example.root, () => {
      if (slot) {
        const entry = { example, slot };
        ensureMounted(example, () => { void activateSlot(entry); });
        if (desiredSlot === slot && activeSlot !== slot) {
          void activateSlot(entry);
        }
      } else {
        ensureMounted(example).run();
      }
    });
    observer.observe(example.root);
  }
}

export function mountPlaygrounds(page: HTMLElement, base: URL, signal: AbortSignal) {
  const examples = [...page.querySelectorAll<HTMLElement>(".ebi-widget")].map((root): Example => {
    const source = root.querySelector(".ebi-editor-fallback code")!.textContent;
    const example: Example = { root, source };
    const copy = root.querySelector<HTMLElement>(".copy-code")!;
    bindCodeCopy(copy, () => example.model?.source ?? example.source, signal);
    return example;
  });
  void mountAll(examples, base, signal).catch((error) => {
    if (signal.aborted) return;
    for (const { root } of examples) {
      root.querySelector(".ebi-preview-slot")?.removeAttribute("data-loading");
      root.querySelector(".ebi-evaluation-status")!.textContent = describe(error);
    }
  });
}

async function standalonePlayer(root: HTMLElement, base: URL) {
  try {
    const example = await fetch("./hello.ebi");
    if (!example.ok) throw new Error("Could not load the Ebi example");
    const source = await example.text();
    root.innerHTML = playgroundMarkup(source, "animation", { lineNumbers: true, foldControls: true });
    await mountAll([{ root, source }], base, new AbortController().signal);
  } catch (error) {
    root.textContent = describe(error);
  }
}
const standalone = document.querySelector<HTMLElement>("#standalone");
if (standalone) void standalonePlayer(standalone, new URL((document.currentScript as HTMLScriptElement).src));
