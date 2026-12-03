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
  Player: { create(canvas: HTMLCanvasElement, loadDefaultFonts?: boolean, frameRate?: number): Promise<Preview> };
};

const playIcon = "M2 2.5v11c0 1.5 1.27 1.49 1.27 1.49h.13c.25 0 .49-.05.7-.17l9.8-5.6c.43-.24.65-.73.65-1.22s-.22-.98-.65-1.22l-9.8-5.6A1.4 1.4 0 0 0 3.4 1h-.13S2 1 2 2.5Z";
const pauseIcon = "M3 1h3a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1ZM10 1h3a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-3a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1Z";
const template = document.createElement("template");
template.innerHTML = `
  <canvas data-preview width="640" height="360" role="img" aria-label="Ebi animation preview"></canvas>
  <div class="ebi-playbar" hidden>
    <button type="button" aria-label="Play" title="Play">
      <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="${playIcon}"/></svg>
    </button>
    <input class="ebi-timeline" type="range" min="0" step="any" value="0" aria-label="Animation position" hidden>
  </div>
  <div class="ebi-controls">
    <span>Source</span>
    <button type="button" data-run disabled>Run</button>
  </div>
  <output role="status">Loading Ebi…</output>
  <div class="ebi-editor">
    <canvas tabindex="0" role="textbox" aria-label="Source" aria-multiline="true"></canvas>
    <div class="ebi-completions" aria-label="Completions" hidden></div>
  </div>
`;

const modulePath = "main.ebi";
const defaultFrameRate = 60;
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

async function displayFrameRate(signal: AbortSignal) {
  if (document.hidden || signal.aborted) return defaultFrameRate;
  return new Promise<number>((resolve) => {
    const sampleCount = 7;
    const intervals: number[] = [];
    let previous: number | undefined;
    let frame = requestAnimationFrame(sample);
    const timeout = setTimeout(useFallback, 400);
    signal.addEventListener("abort", useFallback, { once: true });

    function useFallback() {
      finish(defaultFrameRate);
    }

    function finish(rate: number) {
      cancelAnimationFrame(frame);
      clearTimeout(timeout);
      signal.removeEventListener("abort", useFallback);
      resolve(rate);
    }

    function sample(now: number) {
      if (previous !== undefined) intervals.push(now - previous);
      previous = now;
      if (intervals.length < sampleCount) {
        frame = requestAnimationFrame(sample);
        return;
      }
      intervals.sort((a, b) => a - b);
      const interval = intervals[Math.floor(sampleCount / 2)];
      const rate = Math.round(1000 / interval);
      const stable = intervals.slice(1, -1).every((sample) => Math.abs(sample - interval) <= interval * 0.2);
      finish(stable && rate >= 24 && rate <= 1000 ? rate : defaultFrameRate);
    }
  });
}

async function mount({ root, original, draft, signal, save, ready }: {
  root: HTMLElement;
  original: string;
  draft: string;
  signal: AbortSignal;
  save(source: string): void;
  ready?(editor: HTMLCanvasElement): void;
}) {
  root.append(template.content.cloneNode(true));
  const editor = root.querySelector<HTMLCanvasElement>(".ebi-editor canvas")!;
  const menu = root.querySelector<HTMLElement>(".ebi-completions")!;
  const canvas = root.querySelector<HTMLCanvasElement>("[data-preview]")!;
  const playbar = root.querySelector<HTMLElement>(".ebi-playbar")!;
  const playback = playbar.querySelector<HTMLButtonElement>("button")!;
  const icon = playback.querySelector("path")!;
  const timeline = root.querySelector<HTMLInputElement>(".ebi-timeline")!;
  const status = root.querySelector<HTMLOutputElement>("output")!;
  const run = root.querySelector<HTMLButtonElement>("[data-run]")!;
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
  connectEditor(editor, menu, model, signal);
  ready?.(editor);
  let player: Preview | undefined;
  let frameRate = defaultFrameRate;
  let duration = 0;
  let indefinite = false;
  let running = false;
  let position = 0;
  let startTime: number | undefined;
  let seekTime: number | undefined;
  let frame = 0;
  let playing: Promise<void> | undefined;
  let drawing: Promise<void> | undefined;

  function setRunning(value: boolean) {
    running = value;
    const action = running ? "Pause" : "Play";
    playback.setAttribute("aria-label", action);
    playback.title = action;
    icon.setAttribute("d", running ? pauseIcon : playIcon);
  }

  function stop() {
    setRunning(false);
    seekTime = undefined;
    cancelAnimationFrame(frame);
    frame = 0;
    playbar.hidden = true;
  }

  function setPosition(time: number) {
    timeline.valueAsNumber = time / 1000;
    timeline.style.setProperty("--played", (100 * time / duration) + "%");
  }

  function schedule() {
    if (!frame && !drawing && (running || seekTime !== undefined)) {
      frame = requestAnimationFrame(draw);
    }
  }

  async function draw(now: number) {
    frame = 0;
    const target = seekTime;
    if (!running && target === undefined) return;
    seekTime = undefined;
    if (target !== undefined) startTime = now - target;
    // Sample frame centers to avoid repeating frames near a boundary due to clock jitter.
    const sample = now + 500 / frameRate;
    startTime ??= sample - position;
    const elapsed = sample - startTime;
    const time = target ?? (indefinite ? elapsed : elapsed % duration);
    try {
      drawing = player!.draw_async(time);
      await drawing;
      position = time;
      if (seekTime === undefined && !playbar.hidden && !timeline.hidden) setPosition(time);
    } catch (error) {
      stop();
      status.textContent = describe(error);
    } finally {
      drawing = undefined;
      schedule();
    }
  }

  async function runSource() {
    stop();
    run.disabled = true;
    status.textContent = "Preparing preview…";
    const input = model.source;
    try {
      if (drawing) await drawing.catch(() => {});
      if (signal.aborted) return;
      if (!player) {
        frameRate = await displayFrameRate(signal);
        if (signal.aborted) return;
        player = await ebi.Player.create(canvas, undefined, frameRate);
      }
      const preview = player;
      if (signal.aborted) return;
      preview.set_source(modulePath, encoder.encode(input));
      duration = 1000 * await preview.load_with_fonts(modulePath);
      indefinite = preview.indefinite;
      if (signal.aborted) return;
      setRunning(indefinite || duration > 0);
      playbar.hidden = !running;
      timeline.hidden = indefinite || duration <= 0;
      seekTime = 0;
      if (!timeline.hidden) {
        timeline.max = String(duration / 1000);
        setPosition(0);
      }
      status.textContent = "";
      schedule();
    } catch (error) {
      if (!signal.aborted) status.textContent = describe(error);
    } finally {
      run.disabled = false;
    }
  }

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
  playback.addEventListener("click", () => {
    setRunning(!running);
    if (running) {
      startTime = undefined;
      schedule();
    }
  });
  timeline.addEventListener("input", () => {
    seekTime = timeline.valueAsNumber * 1000;
    setPosition(seekTime);
    schedule();
  });
  run.addEventListener("click", () => { playing = runSource(); });
  playing = runSource();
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
        ready(editor) {
          pre.hidden = true;
          if (document.activeElement === summary) editor.focus({ preventScroll: true });
        },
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
