import { connectEditor, type EditorModel } from "./editor";
import { pauseIcon, playIcon, playgroundMarkup } from "./playground-markup";
import { copyCode } from "./code-copy";

type Preview = {
  resize(width: number, height: number): void;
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

const modulePath = "main.ebi";
const defaultFrameRate = 60;
const encoder = new TextEncoder();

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

async function mount({ root, source, base, signal, copySource = false }: {
  root: HTMLElement;
  source: string;
  base: URL;
  signal: AbortSignal;
  copySource?: boolean;
}) {
  const editor = root.querySelector<HTMLCanvasElement>(".ebi-editor canvas")!;
  const menu = root.querySelector<HTMLElement>(".ebi-completions")!;
  const canvas = root.querySelector<HTMLCanvasElement>("[data-preview]")!;
  const playbar = root.querySelector<HTMLElement>(".ebi-playbar")!;
  const playback = root.querySelector<HTMLButtonElement>("[data-playback]")!;
  const icon = playback.querySelector("path")!;
  const timeline = root.querySelector<HTMLInputElement>(".ebi-timeline")!;
  const status = root.querySelector<HTMLOutputElement>("output")!;
  const spinner = root.querySelector<SVGSVGElement>(".ebi-spinner")!;
  const gpu = "gpu" in navigator && navigator.gpu;
  const refreshRate = gpu ? displayFrameRate(signal) : defaultFrameRate;
  const ebi = await runtime(base);
  if (signal.aborted) return;

  const model = new ebi.CodeEditor(source);
  source = model.source;
  if (copySource) root.querySelector(".ebi-editor")!.append(copyCode(() => model.source, signal));
  let player: Preview | undefined;
  let frameRate = defaultFrameRate;
  let duration = 0;
  let indefinite = false;
  let loaded = false;
  let paused = false;
  let position = 0;
  let startTime: number | undefined;
  let seekTime: number | undefined;
  let frame = 0;
  let pendingSize: [number, number] | undefined;
  let drawing: Promise<void> | undefined;
  let reloading: Promise<void> | undefined;
  let reloadTimer = 0;
  let pendingSource: string | undefined = source;

  function setPosition(time: number) {
    timeline.valueAsNumber = time / 1000;
    timeline.style.setProperty("--played", (100 * time / duration) + "%");
  }

  function schedule() {
    if (!signal.aborted && loaded && !frame && !drawing && !reloading &&
        (pendingSize || seekTime !== undefined || !paused && !playback.hidden)) {
      frame = requestAnimationFrame(draw);
    }
  }

  async function draw(now: number) {
    frame = 0;
    const size = pendingSize;
    const still = paused || playback.hidden;
    const target = seekTime ?? (size && still ? position : undefined);
    if (target === undefined && still) return;
    try {
      if (size) player!.resize(...size);
      pendingSize = undefined;
      seekTime = undefined;
      if (target !== undefined) startTime = now - target;
      // Sample frame centers to avoid repeating frames near a boundary due to clock jitter.
      const sample = now + 500 / frameRate;
      startTime ??= sample - position;
      const elapsed = sample - startTime;
      const time = target ?? (indefinite ? elapsed : elapsed % duration);
      drawing = player!.draw_async(time);
      await drawing;
      position = time;
      spinner.toggleAttribute("hidden", true);
      if (seekTime === undefined && !timeline.hidden) setPosition(time);
    } catch (error) {
      if (pendingSize === size) pendingSize = undefined;
      seekTime = undefined;
      playback.hidden = true;
      timeline.hidden = true;
      spinner.toggleAttribute("hidden", true);
      status.textContent = describe(error);
    } finally {
      drawing = undefined;
      schedule();
    }
  }

  async function loadSource(input: string) {
    cancelAnimationFrame(frame);
    frame = 0;
    try {
      if (drawing) await drawing.catch(() => {});
      if (signal.aborted) return;
      spinner.removeAttribute("hidden");
      status.textContent = "";
      if (!player) {
        frameRate = await refreshRate;
        if (signal.aborted) return;
        player = await ebi.Player.create(canvas, undefined, frameRate);
      }
      if (signal.aborted) return;
      showSourceError();
      player.set_source(modulePath, encoder.encode(input));
      duration = 1000 * await player.load_with_fonts(modulePath);
      indefinite = player.indefinite;
      if (signal.aborted) return;
      loaded = true;
      playback.hidden = !indefinite && duration <= 0;
      timeline.hidden = indefinite || playback.hidden;
      const current = seekTime ?? position;
      seekTime = indefinite ? current : Math.min(current, duration);
      if (!timeline.hidden) {
        timeline.max = String(duration / 1000);
        setPosition(seekTime);
      }
    } catch (error) {
      if (!signal.aborted) {
        spinner.toggleAttribute("hidden", true);
        if (input === model.source) {
          const range = error instanceof Error && "range" in error ? error.range : undefined;
          if (Array.isArray(range) && range.length === 2) {
            showSourceError({ range: [range[0], range[1]], message: error instanceof Error ? error.message : describe(error) });
          } else {
            status.textContent = describe(error);
          }
        }
      }
    } finally {
      startTime = undefined;
    }
  }

  function reloadPending() {
    if (reloading || pendingSource === undefined || signal.aborted) return;
    const input = pendingSource;
    pendingSource = undefined;
    reloading = loadSource(input).finally(() => {
      reloading = undefined;
      reloadPending();
      schedule();
    });
  }

  function sourceChanged(input: string) {
    if (!gpu) return;
    pendingSource = undefined;
    clearTimeout(reloadTimer);
    reloadTimer = window.setTimeout(() => {
      pendingSource = input;
      reloadPending();
    }, 200);
  }

  signal.addEventListener("abort", () => {
    clearTimeout(reloadTimer);
    cancelAnimationFrame(frame);
    model.free();
    void Promise.allSettled([reloading, drawing]).then(() => player?.free());
  }, { once: true });
  const showSourceError = connectEditor(editor, menu, model, signal, sourceChanged);
  editor.inert = false;
  if (document.activeElement === root) editor.focus({ preventScroll: true });

  if (!gpu) {
    spinner.toggleAttribute("hidden", true);
    status.textContent = "WebGPU is required to run the preview.";
    return;
  }
  function resizePreview() {
    const rect = canvas.getBoundingClientRect();
    const width = Math.round(rect.width * devicePixelRatio);
    const height = Math.round(rect.height * devicePixelRatio);
    if (width <= 0 || height <= 0) return;
    pendingSize = width === canvas.width && height === canvas.height ? undefined : [width, height];
    schedule();
  }
  function watchPixelDensity() {
    matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener("change", () => {
      resizePreview();
      watchPixelDensity();
    }, { once: true, signal });
  }
  const observer = new ResizeObserver(resizePreview);
  observer.observe(canvas);
  addEventListener("resize", resizePreview, { signal });
  watchPixelDensity();
  signal.addEventListener("abort", () => observer.disconnect(), { once: true });
  playback.addEventListener("click", () => {
    paused = !paused;
    const action = paused ? "Play" : "Pause";
    playback.setAttribute("aria-label", action);
    playback.title = action;
    icon.setAttribute("d", paused ? playIcon : pauseIcon);
    if (!paused) {
      startTime = undefined;
      schedule();
    }
  }, { signal });
  playbar.addEventListener("keydown", (event) => {
    if (event.key !== " " || event.target === playback || playback.hidden ||
        event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    if (!event.repeat) playback.click();
  }, { signal });
  timeline.addEventListener("input", () => {
    seekTime = timeline.valueAsNumber * 1000;
    setPosition(seekTime);
    schedule();
  }, { signal });
  reloadPending();
}

export function mountPlaygrounds(page: HTMLElement, base: URL, signal: AbortSignal) {
  for (const example of page.querySelectorAll(".ebi-example")) {
    const code = example.previousElementSibling!.querySelector("code")!;
    const source = code.textContent;
    const button = example.querySelector<HTMLButtonElement>(".ebi-start")!;
    const widget = example.querySelector<HTMLElement>(".ebi-widget")!;

    function start() {
      const focus = document.activeElement === button;
      button.hidden = true;
      widget.hidden = false;
      if (code.hasAttribute("data-failed")) {
        code.removeAttribute("data-failed");
        widget.innerHTML = playgroundMarkup(source);
      }
      if (focus) {
        widget.tabIndex = -1;
        widget.focus({ preventScroll: true });
      }
      const controller = new AbortController();
      void mount({ root: widget, source, base, copySource: true, signal: AbortSignal.any([signal, controller.signal]) }).catch((error) => {
        if (signal.aborted) return;
        controller.abort();
        code.setAttribute("data-failed", "");
        const status = widget.querySelector("output")!;
        status.textContent = describe(error);
        widget.replaceChildren(status);
        button.textContent = "Retry";
        button.hidden = false;
        if (document.activeElement === widget) button.focus({ preventScroll: true });
      });
    }
    button.addEventListener("click", start, { signal });
    if (!widget.hidden) start();
  }
}

async function standalonePlayer(standalone: HTMLElement, base: URL) {
  try {
    const example = await fetch("./hello.ebi");
    if (!example.ok) throw new Error("Could not load the Ebi example");
    const source = await example.text();
    standalone.innerHTML = playgroundMarkup(source);
    await mount({ root: standalone, source, base, signal: new AbortController().signal });
  } catch (error) {
    standalone.textContent = describe(error);
  }
}
const standalone = document.querySelector<HTMLElement>("#standalone");
if (standalone) void standalonePlayer(standalone, new URL((document.currentScript as HTMLScriptElement).src));
