import { tr } from "./messages";
export type Evaluation = { readonly metadata: string; free(): void };
export type Player = {
  resize(width: number, height: number): void;
  show(evaluation: Evaluation): number;
  readonly page_count: number;
  draw_page(page: number, elapsedMs?: number): Promise<boolean>;
  prepare_playback(milliseconds?: number): Promise<void>;
  draw_async(milliseconds: number, playing?: boolean, waitForFrame?: boolean, frameIndex?: bigint): Promise<boolean>;
  draw_inspector(runs: string): Uint32Array;
  readonly indefinite: boolean;
  readonly frame_count: bigint;
  frame_index(milliseconds: number): bigint;
  readonly needs_recovery: boolean;
  readonly video_pending: boolean;
  free(): void;
};

export const defaultFrameRate = 60;
const defaultPixelBudget = 1280 * 720;
const minimumPixelBudget = 320 * 180;

export function inlinePixelScale(width: number, height: number, budget = defaultPixelBudget) {
  return Math.min(devicePixelRatio, Math.sqrt(budget / (width * height)));
}

export function describe(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

export function freePlayer(canvas: HTMLCanvasElement, player: Player) {
  try {
    (canvas.getContext("webgpu") as { unconfigure(): void } | null)?.unconfigure();
  } finally {
    player.free();
  }
}

let cachedFrameRate: number | undefined;
export async function displayFrameRate(signal: AbortSignal) {
  if (cachedFrameRate !== undefined) return cachedFrameRate;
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
      const detected = stable && rate >= 24 && rate <= 1000 ? rate : defaultFrameRate;
      if (stable && rate >= 24 && rate <= 1000) cachedFrameRate = detected;
      finish(detected);
    }
  });
}

export function mountPreview(
  panel: HTMLElement,
  createPlayer: (canvas: HTMLCanvasElement) => Promise<Player>,
  refreshRate: Promise<number>,
  signal: AbortSignal,
  initialPixelBudget = defaultPixelBudget,
) {
  const previewBox = panel.querySelector<HTMLElement>(".ebi-preview")!;
  let canvas = panel.querySelector<HTMLCanvasElement>("[data-preview]")!;
  const playbar = panel.querySelector<HTMLElement>(".ebi-playbar")!;
  const playback = panel.querySelector<HTMLButtonElement>("[data-playback]")!;
  const pages = playbar.querySelector<HTMLElement>(".ebi-pages")!;
  const pageLabel = pages.querySelector<HTMLElement>("[data-page]")!;
  const previous = pages.querySelector<HTMLButtonElement>("[data-previous]")!;
  const next = pages.querySelector<HTMLButtonElement>("[data-next]")!;
  const fullscreen = pages.querySelector<HTMLButtonElement>("[data-fullscreen]")!;
  const timeline = panel.querySelector<HTMLInputElement>(".ebi-timeline")!;
  const status = panel.querySelector<HTMLOutputElement>("output")!;
  const stage = panel.querySelector<HTMLElement>(".ebi-loading-stage")!;
  const session = new AbortController();
  const onOuterAbort = () => { void dispose(false); };
  signal.addEventListener("abort", onOuterAbort, { once: true });
  const activeSignal = session.signal;

  const hidePlaybar = () => {
    playback.hidden = timeline.hidden = pages.hidden = true;
    previewBox.tabIndex = -1;
    playbar.setAttribute("aria-hidden", "true");
  };
  panel.removeAttribute("data-inactive");
  panel.removeAttribute("data-controls-visible");
  playback.setAttribute("aria-label", tr("Pause"));
  playback.title = tr("Pause");
  playback.removeAttribute("data-paused");
  hidePlaybar();
  status.textContent = "";

  let requested: Evaluation | undefined;
  let applied: Evaluation | undefined;
  let player: Promise<Player> | undefined;
  let duration = 0;
  let frameCount = 0;
  let indefinite = false;
  let paused = false;
  let position = 0;
  let lastFrame = 0;
  let playbackClock: { startedAt: number; lastTick: number } | undefined;
  let seekTime: number | undefined;
  let frame = 0;
  let drawing: Promise<void> | undefined;
  let dirtySize = true;
  let failed = false;
  let recovering = false;
  let pixelBudget = initialPixelBudget;
  let attemptedPixels = canvas.width * canvas.height;
  let onScreen = false;
  let preparing = false;
  let disposed: Promise<void> | undefined;
  let hoveringPreview = false;
  let hoveringPlaybar = false;
  let scrubbing = false;
  let hideTimer = 0;
  const clearHideTimer = () => {
    clearTimeout(hideTimer);
    hideTimer = 0;
  };
  let frameRate = defaultFrameRate;
  void refreshRate.then((rate) => { frameRate = rate; });

  function hideControls() {
    clearHideTimer();
    panel.removeAttribute("data-controls-visible");
  }

  function showControls() {
    clearHideTimer();
    panel.setAttribute("data-controls-visible", "");
    if ((!paused || page) && !hoveringPlaybar && !scrubbing) {
      hideTimer = window.setTimeout(hideControls, 3000);
    }
  }

  function setPosition(time: number) {
    timeline.valueAsNumber = time / 1000;
    timeline.style.setProperty("--played", (100 * time / duration) + "%");
  }

  function setPaused(next: boolean) {
    paused = next;
    const action = paused ? tr("Play") : tr("Pause");
    playback.setAttribute("aria-label", action);
    playback.title = action;
    playback.toggleAttribute("data-paused", paused);
    playbackClock = undefined;
    if (hoveringPreview) showControls();
    schedule();
  }

  function preparePlayer() {
    if (!player) {
      player = createPlayer(canvas);
      // The preview can still be waiting for evaluation when initialization finishes.
      void player.catch(() => {});
    }
    return player;
  }

  const maxPreviewTextureDim = 4096;
  function backingSize() {
    const { width, height } = canvas.getBoundingClientRect();
    if (width <= 0 || height <= 0) return [0, 0] as const;
    const scale = Math.min(
      inlinePixelScale(width, height, pixelBudget),
      maxPreviewTextureDim / Math.max(width, height),
    );
    return [Math.round(width * scale), Math.round(height * scale)] as const;
  }

  type Page = { index: number; moving: boolean; started?: number };
  let page: Page | undefined;
  let drawnPage: Page | undefined;
  let pageCount = 0;
  let videoPending = false;

  function updatePages() {
    if (!page) return;
    pageLabel.textContent = (page.index + 1) + " / " + pageCount;
    previous.disabled = page.index === 0;
    next.disabled = page.index + 1 >= pageCount;
  }

  function turn(direction: number) {
    if (!page || (direction > 0 ? next.disabled : previous.disabled)) return;
    page = { index: page.index + direction, moving: direction > 0 };
    updatePages();
    previewBox.focus({ preventScroll: true });
    schedule();
  }

  function exitFullscreen() {
    if (document.fullscreenElement === previewBox) void document.exitFullscreen();
  }

  function schedule() {
    if (!activeSignal.aborted && onScreen && requested && !failed && !frame && !drawing &&
        (applied !== requested || dirtySize || page !== drawnPage || page?.moving || seekTime !== undefined || videoPending || !paused && !playback.hidden)) {
      frame = requestAnimationFrame((now) => {
        frame = 0;
        drawing = draw(now).finally(() => {
          drawing = undefined;
          schedule();
        });
      });
    }
  }

  async function draw(now: number) {
    const evaluation = requested!;
    let target = page;
    const stale = () => activeSignal.aborted || requested !== evaluation || target !== page;
    let renderer: Player | undefined;
    let seek: number | undefined;
    try {
      if (!applied) setRenderStage(tr("Starting graphics…"));
      renderer = await preparePlayer();
      if (stale()) return;
      const firstFrame = applied !== evaluation;
      if (firstFrame) {
        setRenderStage(tr("Preparing graphics…"));
        const nextDuration = 1000 * renderer.show(evaluation);
        pageCount = renderer.page_count;
        target = page = pageCount ? { index: 0, moving: true } : undefined;
        if (!target) exitFullscreen();
        const nextIndefinite = renderer.indefinite;
        const start = target ? 0 : seekTime ?? position;
        await renderer.prepare_playback(applied ? undefined : nextIndefinite ? start : Math.min(start, nextDuration));
        if (stale()) return;
        duration = nextDuration;
        indefinite = nextIndefinite;
        frameCount = indefinite ? 0 : Number(renderer.frame_count);
        playback.hidden = !!target || !indefinite && duration <= 0;
        pages.hidden = !target;
        previewBox.tabIndex = target ? 0 : -1;
        fullscreen.hidden = !document.fullscreenEnabled;
        videoPending = false;
        updatePages();
        playbar.setAttribute("aria-hidden", String(playback.hidden && pages.hidden));
        timeline.hidden = indefinite || playback.hidden;
        position = indefinite ? position : Math.min(position, duration);
        seekTime = indefinite ? seekTime ?? position : Math.min(seekTime ?? position, duration);
        playbackClock = undefined;
        if (!timeline.hidden) timeline.max = String(duration / 1000);
        applied = evaluation;
      }
      const resizing = dirtySize;
      if (resizing) {
        dirtySize = false;
        const [width, height] = backingSize();
        if (width > 0 && height > 0) {
          attemptedPixels = width * height;
          renderer.resize(width, height);
        }
      }
      if (target) {
        seekTime = undefined;
        const tick = performance.now();
        const elapsed = target.moving ? tick - (target.started ??= tick) : undefined;
        const reached = await renderer.draw_page(target.index, elapsed);
        if (stale()) return;
        drawnPage = target;
        if (reached) target.moving = false;
        if (firstFrame || panel.hasAttribute("data-loading")) ready();
        return;
      }
      drawnPage = undefined;
      seek = seekTime;
      seekTime = undefined;
      const playing = !paused && !playback.hidden;
      const advancing = playing && !firstFrame && !resizing && seek === undefined;
      let time = seek ?? position;
      let playbackFrame: number | undefined;
      const step = 1000 / frameRate;
      const clock = advancing ? (playbackClock ??= { startedAt: now, lastTick: 0 }) : undefined;
      const tick = clock ? Math.round((now - clock.startedAt) / step) : 0;
      if (clock) {
        if (tick <= clock.lastTick) return;
        // Skip display intervals that elapsed while the renderer was busy.
        const next = lastFrame + tick - clock.lastTick;
        playbackFrame = indefinite ? next : next % frameCount;
        const start = playbackFrame * step;
        // Sample the center of each frame, including the final partial frame.
        time = start + (indefinite ? step : Math.min(step, duration - start)) / 2;
      }
      if (firstFrame) setRenderStage(tr("Drawing the first frame…"));
      const redrawing = resizing && !firstFrame && seek === undefined && lastFrame >= 0;
      const frameIndex = redrawing ? BigInt(lastFrame) : playbackFrame === undefined ? undefined : BigInt(playbackFrame);
      let painted = await renderer.draw_async(time, playing && (firstFrame || advancing || redrawing), firstFrame, frameIndex);
      if (clock && !painted && renderer.video_pending) {
        // A decoder reply just after rAF can still make this display deadline.
        await new Promise<void>((resolve) => setTimeout(resolve, step / 8));
        if (stale() || seekTime !== undefined ||
            clock !== playbackClock || Math.round((performance.now() - clock.startedAt) / step) > tick) return;
        painted = await renderer.draw_async(time, true, false, frameIndex);
      }
      if (stale()) return;
      videoPending = renderer.video_pending;
      if (!painted) {
        if (resizing) {
          dirtySize = true;
          seekTime ??= seek;
        }
        if (resizing || advancing) return;
      }
      if (clock) clock.lastTick = tick;
      else if (firstFrame || seek !== undefined) {
        playbackClock = !paused && onScreen ? { startedAt: performance.now(), lastTick: 0 } : undefined;
      }
      position = time;
      if (!redrawing) lastFrame = playbackFrame ?? Number(renderer.frame_index(time));
      if (!indefinite) lastFrame = Math.min(lastFrame, frameCount - 1);
      if (firstFrame) ready();
      if (seekTime === undefined && !timeline.hidden) setPosition(time);
    } catch (error) {
      videoPending = false;
      if (!renderer) player = undefined;
      if (stale()) return;
      if (renderer?.needs_recovery) {
        player = applied = undefined;
        freePlayer(canvas, renderer);
        const smallerBudget = Math.max(minimumPixelBudget, Math.floor(attemptedPixels / 4));
        if (!recovering || smallerBudget < pixelBudget) {
          recovering = true;
          pixelBudget = Math.min(pixelBudget, smallerBudget);
          seekTime ??= seek;
          const [width, height] = backingSize();
          // Recreate the canvas context as well as the device after a GPU failure.
          const replacement = canvas.cloneNode(false) as HTMLCanvasElement;
          observer.unobserve(canvas);
          visibility.unobserve(canvas);
          if (width > 0 && height > 0) {
            replacement.width = width;
            replacement.height = height;
            attemptedPixels = width * height;
          }
          canvas.replaceWith(replacement);
          canvas = replacement;
          observer.observe(canvas);
          visibility.observe(canvas);
          dirtySize = true;
          setStage(tr("Restarting graphics…"));
          return;
        }
      }
      failed = true;
      exitFullscreen();
      hidePlaybar();
      if (!preparing) stopLoading();
      status.textContent = describe(error);
    } finally {
      if (!activeSignal.aborted && requested !== evaluation) seekTime ??= seek;
    }
  }

  function ready() {
    panel.setAttribute("data-preview-ready", "");
    if (!preparing) stopLoading();
  }

  function resize() {
    dirtySize = true;
    schedule();
  }
  function watchPixelDensity() {
    matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener("change", () => {
      resize();
      watchPixelDensity();
    }, { once: true, signal: activeSignal });
  }
  const observer = new ResizeObserver(resize);
  observer.observe(canvas);
  const visibility = new IntersectionObserver((entries) => {
    const entry = entries.findLast(({ target }) => target === canvas);
    if (activeSignal.aborted || !entry) return;
    onScreen = entry.isIntersecting;
    playbackClock = undefined;
    if (onScreen && !failed) {
      preparePlayer();
    } else if (!onScreen) {
      cancelAnimationFrame(frame);
      frame = 0;
    }
    schedule();
  });
  visibility.observe(canvas);
  document.addEventListener("visibilitychange", () => { playbackClock = undefined; }, { signal: activeSignal });
  addEventListener("resize", resize, { signal: activeSignal });
  watchPixelDensity();
  previous.addEventListener("click", () => turn(-1), { signal: activeSignal });
  next.addEventListener("click", () => turn(1), { signal: activeSignal });
  fullscreen.addEventListener("click", () => {
    if (document.fullscreenElement === previewBox) exitFullscreen();
    else void previewBox.requestFullscreen().catch((error) => { status.textContent = describe(error); });
    previewBox.focus({ preventScroll: true });
  }, { signal: activeSignal });
  previewBox.addEventListener("fullscreenchange", () => {
    fullscreen.ariaLabel = document.fullscreenElement === previewBox ? tr("Exit fullscreen") : tr("Fullscreen");
    resize();
  }, { signal: activeSignal });
  previewBox.addEventListener("keydown", (event) => {
    if (!page || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (event.key === " " && event.target instanceof HTMLButtonElement) return;
    switch (event.key) {
      case "ArrowRight": case "PageDown": case " ": if (!event.repeat) turn(1); break;
      case "ArrowLeft": case "PageUp": if (!event.repeat) turn(-1); break;
      case "F11": if (!event.repeat && !fullscreen.hidden) fullscreen.click(); break;
      case "Escape": exitFullscreen(); break;
      default: return;
    }
    event.preventDefault();
    event.stopPropagation();
  }, { signal: activeSignal });
  playback.addEventListener("click", () => setPaused(!paused), { signal: activeSignal });
  playbar.addEventListener("keydown", (event) => {
    if (event.key !== " " || event.target instanceof HTMLButtonElement || playback.hidden ||
        event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    if (!event.repeat) playback.click();
  }, { signal: activeSignal });
  timeline.addEventListener("input", () => {
    seekTime = timeline.valueAsNumber * 1000;
    setPosition(seekTime);
    schedule();
  }, { signal: activeSignal });

  const revealPreview = () => {
    hoveringPreview = true;
    showControls();
  };
  for (const type of ["pointerenter", "pointermove"] as const) {
    previewBox.addEventListener(type, revealPreview, { signal: activeSignal });
  }
  previewBox.addEventListener("pointerleave", () => {
    hoveringPreview = false;
    hoveringPlaybar = false;
    if (!scrubbing) hideControls();
  }, { signal: activeSignal });
  playbar.addEventListener("pointerenter", () => {
    hoveringPlaybar = true;
    clearHideTimer();
    panel.setAttribute("data-controls-visible", "");
  }, { signal: activeSignal });
  playbar.addEventListener("pointerleave", () => {
    hoveringPlaybar = false;
    if (hoveringPreview) showControls();
  }, { signal: activeSignal });
  timeline.addEventListener("pointerdown", () => {
    scrubbing = true;
    clearHideTimer();
  }, { signal: activeSignal });
  const endScrub = () => {
    if (!scrubbing) return;
    scrubbing = false;
    if (hoveringPreview) showControls();
    else hideControls();
  };
  for (const type of ["pointerup", "pointercancel"] as const) {
    window.addEventListener(type, endScrub, { signal: activeSignal });
  }

  function dispose(showInactive = true): Promise<void> {
    if (disposed) return disposed;
    signal.removeEventListener("abort", onOuterAbort);
    exitFullscreen();
    fullscreen.ariaLabel = tr("Fullscreen");
    session.abort();
    observer.disconnect();
    visibility.disconnect();
    cancelAnimationFrame(frame);
    frame = 0;
    hideControls();
    if (showInactive) {
      panel.removeAttribute("data-loading");
      panel.removeAttribute("data-preview-ready");
      panel.setAttribute("data-inactive", "");
      hidePlaybar();
      status.textContent = "";
    }
    disposed = Promise.allSettled([drawing, player]).then(([, initialized]) => {
      if (initialized.status === "fulfilled" && initialized.value) {
        freePlayer(canvas, initialized.value);
      }
      if (showInactive && canvas.isConnected) {
        canvas.replaceWith(canvas.cloneNode(false));
      }
    });
    return disposed;
  }

  function show(evaluation: Evaluation) {
    preparing = false;
    hidePlaybar();
    page = undefined;
    requested = evaluation;
    failed = false;
    recovering = false;
    status.textContent = "";
    setStage(applied ? tr("Preparing graphics…") : tr("Starting graphics…"));
    schedule();
  }

  function prepareAnimation() {
    preparing = true;
    setStage(panel.hasAttribute("data-preview-ready") ? tr("Updating animation…") : tr("Preparing animation…"));
  }

  function setStage(message: string) {
    panel.toggleAttribute("data-loading", true);
    if (stage.textContent !== message) stage.textContent = message;
  }

  function setRenderStage(message: string) {
    if (!preparing && panel.hasAttribute("data-loading")) setStage(message);
  }

  function stopLoading() {
    preparing = false;
    panel.removeAttribute("data-loading");
  }

  function present() {
    if (page) {
      page = { index: 0, moving: true };
      updatePages();
    } else if (!playback.hidden) {
      seekTime = 0;
      setPaused(false);
    }
    if (document.fullscreenEnabled && document.fullscreenElement !== previewBox) {
      void previewBox.requestFullscreen().catch((error) => { status.textContent = describe(error); });
    }
    previewBox.focus({ preventScroll: true });
    schedule();
  }

  return { prepareAnimation, show, stopLoading, present, dispose };
}
