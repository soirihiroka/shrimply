import type { Player } from "./preview";

// The tree owns expansion, layout, selection and accessibility. The GPU canvas
// paints its visible text runs in place when the browser supports WebGPU.
export function inspectorTextLayer(
  section: HTMLElement,
  createPlayer: (canvas: HTMLCanvasElement) => Promise<Player>,
  loadFonts: () => Promise<void>,
  signal: AbortSignal,
) {
  const content = section.querySelector<HTMLElement>(".ebi-result-content")!;
  const canvas = section.querySelector<HTMLCanvasElement>(".ebi-inspector-canvas")!;
  const painted = new Set<HTMLElement>();
  let player: Player | undefined;
  let active = false;
  let visible = false;
  let failed = false;
  let pending = false;
  let frame = 0;

  function restoreText() {
    canvas.style.visibility = "hidden";
    for (const element of painted) element.removeAttribute("data-gpu-text");
    painted.clear();
  }

  function schedule() {
    if (!active || !visible || failed || signal.aborted || pending || frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      pending = true;
      void paint().finally(() => { pending = false; });
    });
  }

  async function paint() {
    try {
      if (!player) {
        await loadFonts();
        if (signal.aborted || !active || !visible) return;
        player = await createPlayer(canvas);
        if (signal.aborted) {
          player.free();
          return;
        }
      }
      if (!active || !visible) return;
      if (content.contains(getSelection()?.anchorNode ?? null) && !getSelection()?.isCollapsed) {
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
      const drawn = player.draw_inspector(JSON.stringify(runs));
      restoreText();
      for (const index of drawn) {
        const element = elements[index];
        element.setAttribute("data-gpu-text", "");
        painted.add(element);
      }
      if (drawn.length) canvas.style.visibility = "visible";
    } catch {
      failed = true;
      restoreText();
      canvas.hidden = true;
    }
  }

  const intersection = new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    schedule();
  });
  intersection.observe(section);
  const resize = new ResizeObserver(schedule);
  resize.observe(content);
  content.addEventListener("scroll", schedule, { passive: true, signal });
  content.addEventListener("toggle", schedule, { capture: true, signal });
  addEventListener("resize", schedule, { signal });
  document.addEventListener("selectionchange", schedule, { signal });
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", schedule, { signal });
  signal.addEventListener("abort", () => {
    intersection.disconnect();
    resize.disconnect();
    cancelAnimationFrame(frame);
    restoreText();
    player?.free();
  }, { once: true });

  return (tree: boolean) => {
    restoreText();
    active = tree;
    canvas.hidden = !tree || failed;
    if (tree) schedule();
  };
}
