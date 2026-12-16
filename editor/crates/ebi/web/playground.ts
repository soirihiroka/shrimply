import { connectEditor, type EditorGpu, type EditorModel } from "./editor";
import { editorHeight, playgroundMarkup, previewHeight, previewWidth } from "./playground-markup";
import { bindCodeCopy } from "./code-copy";
import { highlightSource, type EbiCodeTools } from "./code-highlight";
import { defaultFrameRate, describe, displayFrameRate, mountPreview, type Evaluation, type Player } from "./preview";
import { showResult, type ResultValue } from "./result-inspector";
import { reflectionFields, type ReflectedInput } from "./reflection";
import { inspectorTextLayer } from "./inspector-gpu";

type Evaluator = {
  evaluate(source: string, overrides: string): Promise<Evaluation>;
  free(): void;
};
type EbiWeb = EbiCodeTools & {
  default(options: { module_or_path: Response }): Promise<unknown>;
  load_editor_font(): Promise<void>;
  configure_video_worker(url: string): void;
  CodeEditor: new (source: string) => EditorModel;
  EditorGpu: { create(): Promise<EditorGpu> };
  Evaluator: new (width: number, height: number, frameRate: number, captureResult: boolean) => Evaluator;
  Player: { create(canvas: HTMLCanvasElement, loadDefaultFonts: boolean): Promise<Player> };
};
type Metadata = { result: ResultValue | null; inputs: ReflectedInput[] };
type Example = {
  root: HTMLElement;
  source: string;
  model?: EditorModel;
};

// The docs build fingerprints hosted assets. Dev and standalone use the original names.
declare const EBI_RUNTIME_PATHS: Record<string, string>;
const runtimePaths: Record<string, string> = typeof EBI_RUNTIME_PATHS === "undefined" ? {} : EBI_RUNTIME_PATHS;
function runtimeUrl(base: URL, file: string) {
  return new URL("./pkg/" + (runtimePaths[file] ?? file), base);
}

async function loadRuntime(base: URL, name: string): Promise<[EbiWeb, Response]> {
  if (base.protocol !== "file:") {
    return Promise.all([
      import(/* @vite-ignore */ runtimeUrl(base, name + ".js").href) as Promise<EbiWeb>,
      fetch(runtimeUrl(base, name + "_bg.wasm.gz")),
    ]);
  }
  const globals = window as Window & { ebiLocal?: EbiWeb & { gzip: string } };
  try {
    for (const suffix of ["_local.js", "_local.1.js"]) {
      const script = document.createElement("script");
      script.src = new URL(`./pkg/${name}${suffix}`, base).href;
      await new Promise<void>((resolve, reject) => {
        script.onload = () => resolve();
        script.onerror = () => reject(new Error(`Could not load ${name}${suffix}`));
        document.head.append(script);
      }).finally(() => script.remove());
    }
    const { gzip, ...ebi } = globals.ebiLocal!;
    return [ebi, new Response(Uint8Array.from(atob(gzip), (character) => character.charCodeAt(0)))];
  } finally {
    delete globals.ebiLocal;
  }
}

let loading: Promise<EbiWeb & { webgpu: boolean }> | undefined;
export function loadEbiRuntime(base: URL) {
  loading ??= (async () => {
    // Some browsers expose navigator.gpu but have no usable adapter.
    const gpu = (navigator as Navigator & { gpu?: { requestAdapter(): Promise<unknown> } }).gpu;
    const webgpu = !!await gpu?.requestAdapter().catch(() => null);
    const [ebi, wasm] = await loadRuntime(base, webgpu ? "ebi_web" : "ebi_gl");
    if (!wasm.ok || !wasm.body) throw new Error("Could not load the Ebi WebAssembly runtime");
    await ebi.default({
      module_or_path: new Response(wasm.body.pipeThrough(new DecompressionStream("gzip")), {
        headers: { "Content-Type": "application/wasm" },
      }),
    });
    if (base.protocol !== "file:") {
      ebi.configure_video_worker(runtimeUrl(base, "ika-video-worker.js").href);
    }
    return { ...ebi, webgpu };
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
  createEditorGpu: () => Promise<EditorGpu>,
  signal: AbortSignal,
  onInteract?: () => void,
) {
  const { root, source } = example;
  const editor = root.querySelector<HTMLCanvasElement>(".ebi-editor canvas")!;
  const status = root.querySelector<HTMLOutputElement>(".ebi-evaluation-status")!;
  const result = root.querySelector<HTMLElement>(".ebi-result");
  const hasPreviewSlot = !!root.querySelector(".ebi-preview-slot");
  const paintInspector = result && createInspector
    ? inspectorTextLayer(result, createInspector, ebi.load_editor_font, signal)
    : undefined;
  const model = new ebi.CodeEditor(source);
  example.model = model;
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

  const showSourceError = connectEditor(editor, model, signal, schedule, createEditorGpu);

  async function evaluate(request: number, source: string, edits: Map<string, string>) {
    const stale = () => signal.aborted || revision !== request;
    const loaded: { evaluation?: Evaluation } = {};
    try {
      preview?.prepareAnimation();
      const rate = hasPreviewSlot ? await frameRate : defaultFrameRate;
      if (stale()) return;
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
        if (stale()) return;
        // A source edit can remove an input or give its key a different type.
        metadata = await load(new Map());
        const retained = reflection.compatible(metadata.inputs, edits);
        if (retained.size === edits.size) throw error;
        edits = retained;
        if (stale()) return;
        reflection.update(metadata.inputs, edits);
        if (edits.size) metadata = await load(edits);
      }
      if (stale()) return;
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
      if (stale()) return;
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

  const setSlotState = (slot: HTMLElement, active: boolean) => {
    slot.toggleAttribute("data-inactive", !active);
    slot.toggleAttribute("data-loading", active);
  };
  // Bind Preview buttons immediately so clicks work even while Wasm is still loading.
  const activateCallbacks = new Map<HTMLElement, () => void>();
  for (const { slot } of previewEntries) {
    setSlotState(slot, slot === desiredSlot);
    slot.querySelector<HTMLButtonElement>("[data-activate-preview]")?.addEventListener("click", () => {
      desiredSlot = slot;
      const activate = activateCallbacks.get(slot);
      if (activate) {
        activate();
        return;
      }
      for (const other of previewEntries) setSlotState(other.slot, other.slot === slot);
    }, { signal });
  }

  const frameRate = previewEntries.length > 0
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
  const createPlayer = async (canvas: HTMLCanvasElement) => {
    const player = await ebi.Player.create(canvas, false);
    if (!ebi.webgpu) {
      const slot = canvas.closest(".ebi-preview-slot");
      if (slot) slot.querySelector<HTMLElement>(".ebi-webgl-warning")!.hidden = false;
    }
    return player;
  };
  let editorDevice: Promise<EditorGpu> | undefined;
  const createEditorGpu = () => editorDevice ??= ebi.load_editor_font().then(async () => {
    const device = await ebi.EditorGpu.create();
    if (signal.aborted) device.free();
    else signal.addEventListener("abort", () => device.free(), { once: true });
    return device;
  });

  type SetupHandle = ReturnType<typeof setupExample>;
  const mounted = new Map<HTMLElement, SetupHandle>();
  let activeSlot: HTMLElement | undefined;
  let activeSwitch = 0;

  function ensureMounted(example: Example, onInteract?: () => void) {
    let handle = mounted.get(example.root);
    if (!handle) {
      handle = setupExample(example, ebi, frameRate, ebi.webgpu ? createPlayer : undefined,
        createEditorGpu, signal, onInteract);
      mounted.set(example.root, handle);
    }
    return handle;
  }

  async function activateSlot(entry: { example: Example; slot: HTMLElement }) {
    if (signal.aborted || activeSlot === entry.slot) return;
    const token = ++activeSwitch;
    const previousSlot = activeSlot;
    activeSlot = entry.slot;
    setSlotState(entry.slot, true);
    if (previousSlot) {
      const previousRoot = previousSlot.closest<HTMLElement>(".ebi-widget");
      const previousHandle = previousRoot ? mounted.get(previousRoot) : undefined;
      if (previousHandle) {
        await previousHandle.detachPreview();
      } else {
        setSlotState(previousSlot, false);
      }
    }
    if (signal.aborted || token !== activeSwitch) return;
    const handle = ensureMounted(entry.example, () => { void activateSlot(entry); });
    const preview = mountPreview(entry.slot, createPlayer, frameRate, signal);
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
    root.innerHTML = playgroundMarkup(source, "animation");
    await mountAll([{ root, source }], base, new AbortController().signal);
  } catch (error) {
    root.textContent = describe(error);
  }
}
const standalone = document.querySelector<HTMLElement>("#standalone");
if (standalone) void standalonePlayer(standalone, new URL((document.currentScript as HTMLScriptElement).src));
