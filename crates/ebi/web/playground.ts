import { connectEditor, type EditorModel } from "./editor";

type Preview = {
  set_source(path: string, bytes: Uint8Array): void;
  load_with_fonts(path: string): Promise<number>;
  draw_async(milliseconds: number): Promise<void>;
  readonly indefinite: boolean;
  free(): void;
};

type EbiWeb = {
  default(options: { module_or_path: Response }): Promise<unknown>;
  CodeEditor: new (source: string) => EditorModel;
  Player: { create(canvas: HTMLCanvasElement): Promise<Preview> };
};

const template = document.createElement("template");
template.innerHTML = `
  <div class="ebi-controls">
    <span>Ebi source</span>
    <button type="button" data-run disabled>Run</button>
    <button type="button" data-pause disabled>Pause</button>
    <button type="button" data-reset disabled>Reset</button>
  </div>
  <div class="ebi-editor">
    <canvas tabindex="0" role="textbox" aria-label="Ebi source" aria-multiline="true"></canvas>
    <div class="ebi-completions" aria-label="Completions" hidden></div>
  </div>
  <canvas data-preview width="640" height="360" role="img" aria-label="Ebi animation preview"></canvas>
  <output role="status">Loading Ebi…</output>
`;

const modulePath = "main.ebi";
const encoder = new TextEncoder();
const base = new URL((document.currentScript as HTMLScriptElement).src);

async function loadRuntime(): Promise<[EbiWeb, Response]> {
  if (base.protocol !== "file:") {
    return Promise.all([
      import(new URL("./pkg/ebi_web.js", base).href) as Promise<EbiWeb>,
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
function runtime() {
  loading ??= (async () => {
    const [ebi, wasm] = await loadRuntime();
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

function describe(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

async function mount({ root, original, draft, signal, save, ready }: {
  root: HTMLElement;
  original: string;
  draft: string;
  signal: AbortSignal;
  save(source: string): void;
  ready?(): void;
}) {
  root.append(template.content.cloneNode(true));
  const editor = root.querySelector<HTMLCanvasElement>(".ebi-editor canvas")!;
  const menu = root.querySelector<HTMLElement>(".ebi-completions")!;
  const canvas = root.querySelector<HTMLCanvasElement>("[data-preview]")!;
  const status = root.querySelector<HTMLOutputElement>("output")!;
  const run = root.querySelector<HTMLButtonElement>("[data-run]")!;
  const pause = root.querySelector<HTMLButtonElement>("[data-pause]")!;
  const reset = root.querySelector<HTMLButtonElement>("[data-reset]")!;
  editor.style.height = (24 + 22 * Math.min(13, Math.max(5, original.split("\n").length))) + "px";

  let ebi: EbiWeb;
  try {
    ebi = await runtime();
  } catch (error) {
    status.textContent = describe(error);
    return;
  }
  if (signal.aborted) return;

  const model = new ebi.CodeEditor(draft);
  const redraw = connectEditor(editor, menu, model, signal);
  ready?.();
  if (root.closest("details")) editor.focus({ preventScroll: true });
  let player: Preview | undefined;
  let frame = 0;
  let generation = 0;
  let playing: Promise<void> | undefined;
  let drawing: Promise<void> | undefined;

  function stop() {
    generation++;
    cancelAnimationFrame(frame);
    pause.disabled = true;
  }

  async function play() {
    stop();
    run.disabled = true;
    reset.disabled = true;
    status.textContent = "Preparing preview…";
    const current = generation;
    const input = model.source;
    try {
      if (drawing) await drawing.catch(() => {});
      if (signal.aborted) return;
      player ??= await ebi.Player.create(canvas);
      const preview = player;
      if (signal.aborted) return;
      preview.set_source(modulePath, encoder.encode(input));
      const duration = 1000 * await preview.load_with_fonts(modulePath);
      const indefinite = preview.indefinite;
      if (signal.aborted) return;
      let startTime: number | undefined;
      async function draw(now: number) {
        startTime ??= now;
        const elapsed = now - startTime;
        try {
          drawing = preview.draw_async(indefinite ? elapsed : duration ? elapsed % duration : 0);
          await drawing;
          if (current === generation && (indefinite || duration > 0)) frame = requestAnimationFrame(draw);
        } catch (error) {
          if (current === generation) {
            stop();
            status.textContent = describe(error);
          }
        } finally {
          drawing = undefined;
        }
      }
      status.textContent = "";
      pause.disabled = !indefinite && duration === 0;
      frame = requestAnimationFrame(draw);
    } catch (error) {
      if (!signal.aborted) status.textContent = describe(error);
    } finally {
      run.disabled = false;
      reset.disabled = false;
    }
  }

  reset.addEventListener("click", () => {
    model.replace(0, model.source.length, original, false);
    model.move_caret(0, false);
    redraw(true);
    if (!run.disabled) run.click();
  });
  reset.disabled = false;
  signal.addEventListener("abort", () => {
    save(model.source);
    model.free();
    stop();
    void Promise.allSettled([playing, drawing]).then(() => player?.free());
  }, { once: true });

  if (!("gpu" in navigator && navigator.gpu)) {
    status.textContent = "WebGPU is required to run the preview.";
    return;
  }
  pause.addEventListener("click", stop);
  run.addEventListener("click", () => { playing = play(); });
  playing = play();
}

for (const code of document.querySelectorAll<HTMLElement>("pre > code[data-ebi-demo]")) {
  const pre = code.parentElement!;
  const original = code.textContent;
  let draft = original;
  const details = document.createElement("details");
  details.name = "ebi-examples";
  details.className = "ebi-example";
  const summary = document.createElement("summary");
  summary.textContent = "Edit and run";
  const widget = document.createElement("div");
  widget.className = "ebi-widget";
  details.append(summary, widget);
  pre.after(details);

  let session: AbortController | undefined;
  details.addEventListener("toggle", () => {
    summary.textContent = details.open ? "Close editor" : "Edit and run";
    if (details.open && !session) {
      session = new AbortController();
      void mount({
        root: widget,
        original,
        draft,
        signal: session.signal,
        save(value) { draft = value; },
        ready() { pre.hidden = true; },
      });
    } else if (!details.open && session) {
      pre.hidden = false;
      session.abort();
      session = undefined;
      widget.replaceChildren();
    }
  });
  if (code.dataset.ebiDemo === "open") details.open = true;
}

async function standalonePlayer(standalone: HTMLElement) {
  try {
    const example = await fetch("./hello.ebi");
    if (!example.ok) throw new Error("Could not load the Ebi example");
    const source = await example.text();
    await mount({ root: standalone, original: source, draft: source, signal: new AbortController().signal, save() {} });
  } catch (error) {
    standalone.textContent = describe(error);
  }
}
const standalone = document.querySelector<HTMLElement>("#standalone");
if (standalone) void standalonePlayer(standalone);
