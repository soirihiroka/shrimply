import type { Player } from "./preview";

type GpuDevice = {
  lost: Promise<unknown>;
  queue: { onSubmittedWorkDone(): Promise<void> };
  destroy(): void;
};

type GpuCanvas = {
  getConfiguration?: () => { device: GpuDevice } | null;
  unconfigure(): void;
};

// The tree owns expansion, layout, selection and accessibility. The GPU canvas
// paints its visible text runs in place when the browser supports WebGPU.
export function inspectorTextLayer(
  section: HTMLElement,
  createPlayer: (canvas: HTMLCanvasElement) => Promise<Player>,
  loadFonts: () => Promise<void>,
  signal: AbortSignal,
) {
  const panel = section.querySelector<HTMLDetailsElement>(".ebi-result-panel")!;
  const content = section.querySelector<HTMLElement>(".ebi-result-content")!;
  const canvas = section.querySelector<HTMLCanvasElement>(".ebi-inspector-canvas")!;
  const painted = new Set<HTMLElement>();
  let player: Player | undefined;
  let device: GpuDevice | undefined;
  let ready = false;
  let active = false;
  let visible = false;
  let failed = false;
  let pending = false;
  let repeat = false;
  let frame = 0;
  let releaseTimer = 0;
  let revision = 0;

  function restoreText() {
    canvas.style.visibility = "hidden";
    for (const element of painted) element.removeAttribute("data-gpu-text");
    painted.clear();
  }

  function invalidate() {
    revision++;
    restoreText();
    schedule();
  }

  function schedule() {
    if (!active || !visible || failed || signal.aborted || frame) return;
    if (pending) {
      repeat = true;
      return;
    }
    frame = requestAnimationFrame(() => {
      frame = 0;
      pending = true;
      void paint().finally(() => {
        pending = false;
        if (repeat) {
          repeat = false;
          schedule();
        }
      });
    });
  }

  function releasePlayer() {
    revision++;
    restoreText();
    const current = player;
    player = undefined;
    device = undefined;
    ready = false;
    if (current) {
      const context = canvas.getContext("webgpu") as GpuCanvas | null;
      const configured = context?.getConfiguration?.()?.device;
      context?.unconfigure();
      configured?.destroy();
      current.free();
    }
  }

  function useFallback() {
    failed = true;
    canvas.hidden = true;
    releasePlayer();
  }

  async function paint() {
    if (!panel.open || !content.clientHeight) return;
    let attemptedPlayer = player;
    try {
      if (!player) {
        await loadFonts();
        if (signal.aborted || !active || !visible || !panel.open) return;
        player = await createPlayer(canvas);
        attemptedPlayer = player;
        if (signal.aborted || !active || !visible || !panel.open) {
          releasePlayer();
          return;
        }
        const context = canvas.getContext("webgpu") as GpuCanvas | null;
        device = context?.getConfiguration?.()?.device;
        if (!device) {
          useFallback();
          return;
        }
        const current = device;
        void current.lost.then(() => {
          if (device === current) useFallback();
        });
      }
      if (!active || !visible) return;
      const selection = getSelection();
      if (selection && !selection.isCollapsed && selection.containsNode(content, true)) {
        restoreText();
        return;
      }

      const viewport = canvas.getBoundingClientRect();
      const ratio = devicePixelRatio;
      const width = Math.round(viewport.width * ratio);
      const height = Math.round(viewport.height * ratio);
      if (width <= 0 || height <= 0) return;
      const range = document.createRange();
      const elements: HTMLElement[] = [];
      const runs: [string, [number, number], number, [number, number, number, number]][] = [];
      for (const element of content.querySelectorAll<HTMLElement>("[data-inspector-text]")) {
        // A closed details body can still return its last layout rectangles.
        if (element.closest("details:not([open]) > .ebi-result-branch")) continue;
        const node = element.firstChild;
        if (!node?.textContent) continue;
        range.selectNode(node);
        const rects = range.getClientRects();
        if (rects.length !== 1) continue;
        const rect = rects[0];
        if (rect.width <= 0 || rect.bottom <= viewport.top || rect.top >= viewport.bottom ||
            rect.right <= viewport.left || rect.left >= viewport.right) continue;
        const style = getComputedStyle(element);
        const channels = style.color.match(/[\d.]+/g)?.map(Number);
        if (!style.color.startsWith("rgb") || !channels || channels.length < 3) continue;
        const [r, g, b, a = 1] = channels;
        elements.push(element);
        runs.push([node.textContent, [
          (rect.left - viewport.left) * ratio,
          (rect.top + rect.height / 2 - viewport.top) * ratio,
        ], parseFloat(style.fontSize) * ratio, [r, g, b, Math.round(a * 255)]]);
      }
      player.resize(width, height);
      const drawing = player;
      const drawnRevision = revision;
      if (!ready) canvas.style.visibility = "visible";
      const drawn = player.draw_inspector(JSON.stringify(runs));
      if (!ready) {
        await device?.queue.onSubmittedWorkDone();
        if (signal.aborted || failed || player !== drawing || !active || !visible || !panel.open ||
            drawnRevision !== revision) return;
        if (!drawn.length) {
          restoreText();
          return;
        }
        ready = true;
      }
      restoreText();
      for (const index of drawn) {
        const element = elements[index];
        element.setAttribute("data-gpu-text", "");
        painted.add(element);
      }
      if (drawn.length) canvas.style.visibility = "visible";
    } catch {
      if (!signal.aborted && active && visible && player === attemptedPlayer) useFallback();
    }
  }

  const intersection = new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    clearTimeout(releaseTimer);
    if (!visible) releaseTimer = window.setTimeout(releasePlayer, 750);
    schedule();
  });
  intersection.observe(content);
  const resize = new ResizeObserver(invalidate);
  resize.observe(content);
  const tree = new MutationObserver(invalidate);
  tree.observe(panel, { subtree: true, childList: true, attributeFilter: ["open"] });
  content.addEventListener("scroll", invalidate, { passive: true, signal });
  addEventListener("resize", invalidate, { signal });
  document.addEventListener("selectionchange", schedule, { signal });
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", schedule, { signal });
  signal.addEventListener("abort", () => {
    intersection.disconnect();
    resize.disconnect();
    tree.disconnect();
    cancelAnimationFrame(frame);
    clearTimeout(releaseTimer);
    releasePlayer();
  }, { once: true });

  return (tree: boolean) => {
    active = tree;
    canvas.hidden = !tree || failed;
    if (tree) invalidate();
    else releasePlayer();
  };
}
