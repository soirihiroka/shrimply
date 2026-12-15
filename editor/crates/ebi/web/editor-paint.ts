export type EditorGpu = { attach(canvas: HTMLCanvasElement): EditorGpuCanvas; free(): void };

type EditorGpuCanvas = {
  begin(width: number, height: number, scale: number): void;
  clip(left: number, width: number, height: number): void;
  end_clip(): void;
  rect(bounds: Float32Array, rgba: Uint8Array, outline: boolean): void;
  chevron(points: Float32Array, rgba: Uint8Array): void;
  glyph(key: string, bounds: Float32Array): boolean;
  upload_glyph(key: string, bounds: Float32Array, width: number, height: number, pixels: Uint8Array): void;
  present(): boolean;
  free(): void;
};

type GpuContext = {
  unconfigure(): void;
  getConfiguration?(): { device: { lost: Promise<unknown> } } | null;
};

type TextContext = CanvasRenderingContext2D & { lang?: string };

let fontVersion = 0;
let fontsObserved = false;

function observeFonts() {
  if (fontsObserved || typeof document === "undefined" || !document.fonts) return;
  fontsObserved = true;
  document.fonts.addEventListener("loadingdone", () => { fontVersion++; });
}

export function editorPaint(canvas: HTMLCanvasElement, font: string, signal: AbortSignal, repaint: (relayout?: boolean) => void, createGpu?: () => Promise<EditorGpu | undefined>) {
  const context = canvas.getContext("2d", { willReadFrequently: true })! as TextContext;
  const colors = new Map<string, Uint8Array>();
  let glyphCanvas: HTMLCanvasElement | undefined;
  let glyphs: TextContext | undefined;
  let layer: HTMLCanvasElement | undefined;
  let gpu: EditorGpuCanvas | undefined;
  let lang = "";
  let scale = 1;
  let frame = 0;
  let presented = false;

  function syncLang() {
    lang = canvas.closest("[lang]")?.getAttribute("lang") ?? "";
    if (glyphCanvas && glyphCanvas.lang !== lang) glyphCanvas.lang = lang;
  }

  function configureText(target: TextContext) {
    target.direction = "ltr";
    if ("lang" in target) target.lang = lang || "inherit";
    target.font = font;
    target.textBaseline = "middle";
  }

  function disposeGpu() {
    cancelAnimationFrame(frame);
    frame = 0;
    presented = false;
    if (layer) {
      (layer.getContext("webgpu") as GpuContext | null)?.unconfigure();
      layer.remove();
      layer = undefined;
    }
    gpu?.free();
    gpu = undefined;
  }

  signal.addEventListener("abort", disposeGpu, { once: true });
  if (createGpu) {
    void createGpu().then(device => {
      if (!device || signal.aborted) return;
      layer = document.createElement("canvas");
      layer.className = "ebi-editor-gpu";
      layer.setAttribute("aria-hidden", "true");
      layer.width = canvas.width;
      layer.height = canvas.height;
      try {
        gpu = device.attach(layer);
        const activeLayer = layer;
        const context = layer.getContext("webgpu") as GpuContext | null;
        void context?.getConfiguration?.()?.device.lost.then(() => {
          if (activeLayer !== layer || signal.aborted) return;
          disposeGpu();
          repaint();
        });
        canvas.after(layer);
        repaint();
      } catch {
        disposeGpu();
        repaint();
      }
    });
  }

  function begin(width: number, height: number, ratio: number) {
    syncLang();
    scale = ratio;
    const pixelWidth = Math.max(1, Math.floor(width * scale));
    const pixelHeight = Math.max(1, Math.floor(height * scale));
    if (canvas.width !== pixelWidth) canvas.width = pixelWidth;
    if (canvas.height !== pixelHeight) canvas.height = pixelHeight;
    context.setTransform(scale, 0, 0, scale, 0, 0);
    configureText(context);
    if (gpu && layer) {
      try {
        if (layer.width !== pixelWidth) layer.width = pixelWidth;
        if (layer.height !== pixelHeight) layer.height = pixelHeight;
        gpu.begin(pixelWidth, pixelHeight, scale);
        return;
      } catch {
        disposeGpu();
      }
    }
    context.clearRect(0, 0, width, height);
  }

  function finish(retry = false) {
    if (!gpu || frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      if (!gpu || signal.aborted) return;
      try {
        if (gpu.present()) {
          if (!presented) context.clearRect(0, 0, canvas.width / scale, canvas.height / scale);
          presented = true;
        } else if (!retry) finish(true);
        else {
          disposeGpu();
          repaint();
        }
      } catch {
        disposeGpu();
        repaint();
      }
    });
  }

  // The font rasterizer supplies immutable glyph runs, including browser font
  // fallback. Ika places and clips those runs alongside GPU-drawn decorations.
  function raster() {
    if (!glyphCanvas) {
      glyphCanvas = document.createElement("canvas");
      if (lang) glyphCanvas.lang = lang;
      glyphs = glyphCanvas.getContext("2d", { willReadFrequently: true })! as TextContext;
    }
    return { image: glyphCanvas, context: glyphs! };
  }

  function rgba(color: string, alpha = 1) {
    const key = `${color}/${alpha}`;
    let bytes = colors.get(key);
    if (!bytes) {
      const { image, context } = raster();
      image.width = image.height = 1;
      context.fillStyle = color;
      context.globalAlpha = alpha;
      context.fillRect(0, 0, 1, 1);
      bytes = new Uint8Array(context.getImageData(0, 0, 1, 1).data);
      colors.set(key, bytes);
    }
    return bytes;
  }

  function text(value: string, x: number, y: number, color: string, alpha = 1) {
    if (!value) return;
    if (!gpu) {
      context.fillStyle = color;
      context.globalAlpha = alpha;
      context.fillText(value, x, y);
      context.globalAlpha = 1;
      return;
    }
    const metrics = context.measureText(value);
    if (metrics.actualBoundingBoxLeft + metrics.actualBoundingBoxRight <= 0) return;
    const left = Math.max(0, Math.floor((x - metrics.actualBoundingBoxLeft) * scale) - 1);
    const top = Math.max(0, Math.floor((y - metrics.actualBoundingBoxAscent) * scale) - 1);
    const right = Math.min(canvas.width, Math.ceil((x + metrics.actualBoundingBoxRight) * scale) + 1);
    const bottom = Math.min(canvas.height, Math.ceil((y + metrics.actualBoundingBoxDescent) * scale) + 1);
    const [width, height] = [right - left, bottom - top];
    if (width <= 0 || height <= 0) return;
    const bounds = Float32Array.of(left / scale, top / scale, width / scale, height / scale);
    const [glyphX, glyphY] = [x - left / scale, y - top / scale];
    const key = `${fontVersion}\0${lang}\0${font}\0${value}\0${color}\0${alpha}\0${scale}\0${width}\0${height}\0${glyphX.toFixed(3)}\0${glyphY.toFixed(3)}`;
    if (gpu.glyph(key, bounds)) return;
    const glyph = raster();
    glyph.image.width = width;
    glyph.image.height = height;
    glyph.context.setTransform(scale, 0, 0, scale, 0, 0);
    configureText(glyph.context);
    glyph.context.fillStyle = color;
    glyph.context.globalAlpha = alpha;
    glyph.context.fillText(value, glyphX, glyphY);
    const pixels = glyph.context.getImageData(0, 0, width, height).data;
    gpu.upload_glyph(key, bounds, width, height, new Uint8Array(pixels.buffer, pixels.byteOffset, pixels.byteLength));
  }

  syncLang();
  configureText(context);
  observeFonts();
  const fonts = document.fonts;
  if (fonts) {
    let pending = false;
    const refresh = () => {
      if (pending || signal.aborted) return;
      pending = true;
      queueMicrotask(() => {
        pending = false;
        if (signal.aborted) return;
        context.font = "10px sans-serif";
        configureText(context);
        repaint(true);
      });
    };
    fonts.addEventListener("loadingdone", refresh, { signal });
    if (!fonts.check(font, "a")) {
      const initialVersion = fontVersion;
      void fonts.load(font, "a").then((faces) => {
        if (!faces.length) return;
        if (fontVersion === initialVersion) fontVersion++;
        refresh();
      }, () => {});
    }
  }
  return {
    begin, finish, text,
    fallback() {
      if (!gpu) return false;
      disposeGpu();
      return true;
    },
    measure(value: string) { return context.measureText(value).width; },
    clip(left: number, width: number, height: number) {
      if (gpu) gpu.clip(left, width, height);
      else {
        context.save();
        context.beginPath();
        context.rect(left, 0, width, height);
        context.clip();
      }
    },
    endClip() { if (gpu) gpu.end_clip(); else context.restore(); },
    rect(x: number, y: number, width: number, height: number, color: string, outline = false) {
      if (gpu) gpu.rect(Float32Array.of(x, y, width, height), rgba(color), outline);
      else if (outline) {
        context.strokeStyle = color;
        context.lineWidth = 1;
        context.strokeRect(x, y, width, height);
      } else {
        context.fillStyle = color;
        context.fillRect(x, y, width, height);
      }
    },
    fold(x: number, y: number, folded: boolean, color: string) {
      const points = folded ? [x - 2, y - 3, x + 1, y, x - 2, y + 3] : [x - 3, y - 1.5, x, y + 1.5, x + 3, y - 1.5];
      if (gpu) gpu.chevron(Float32Array.from(points), rgba(color, 0.6));
      else {
        context.strokeStyle = color;
        context.globalAlpha = 0.6;
        context.lineWidth = 1.25;
        context.beginPath();
        context.moveTo(points[0], points[1]);
        context.lineTo(points[2], points[3]);
        context.lineTo(points[4], points[5]);
        context.stroke();
        context.globalAlpha = 1;
      }
    },
  };
}
