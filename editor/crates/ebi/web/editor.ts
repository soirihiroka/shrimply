import { editorHeight, editorRowHeight } from "./playground-markup";
import { describe, inlinePixelScale } from "./preview";

const isMac = navigator.platform.startsWith("Mac");
const controlPressed = ({ ctrlKey, metaKey }: KeyboardEvent | PointerEvent) => ctrlKey || (isMac && metaKey);
const modifiers = (event: KeyboardEvent | PointerEvent) => ({
  control: controlPressed(event),
  shift: event.shiftKey,
  alt: event.altKey,
  meta: event.metaKey,
});
type Run = [kind: string, text: string];
type Severity = "error" | "warning" | "unused";

export type EditorGpu = {
  attach(canvas: HTMLCanvasElement): Promise<EditorCanvas>;
  free(): void;
};
type EditorCanvas = {
  draw(model: EditorModel, width: number, height: number, scale: number, dark: boolean): Float32Array;
  free(): void;
};
export type EditorModel = {
  source: string;
  input_text(): string;
  input_bounds(start: number, end: number): Float32Array;
  pointer(kind: string, input: string): boolean;
  scroll(x: number, y: number): boolean;
  focus(focused: boolean): void;
  selection(): Uint32Array;
  clipboard(event: ClipboardEvent): void;
  shortcut(json: string): boolean;
  hover(x: number, y: number): [Run[], string, [string, Severity] | null, string] | null;
  set_preview_error(json: string): void;
  replace(start: number, end: number, text: string, typing: boolean): void;
  compose(start: number, end: number, text: string, anchor: number, caret: number): void;
  commit_composition(): void;
  command(action: string, extend: boolean, byWord: boolean): boolean;
  free(): void;
};

type EditContextBridge = EventTarget & {
  text: string;
  updateText(start: number, end: number, text: string): void;
  updateSelection(start: number, end: number): void;
  updateControlBounds(bounds: DOMRect): void;
  updateSelectionBounds(bounds: DOMRect): void;
  updateCharacterBounds(start: number, bounds: DOMRect[]): void;
};
type TextUpdate = Event & {
  text: string;
  updateRangeStart: number;
  updateRangeEnd: number;
  selectionStart: number;
  selectionEnd: number;
};

export function connectEditor(canvas: HTMLCanvasElement, model: EditorModel, signal: AbortSignal,
  onSourceChange: () => void, createGpu: () => Promise<EditorGpu>) {
  const editor = canvas.parentElement!;
  const popup = editor.querySelector<HTMLElement>(".ebi-hover")!;
  const fallback = editor.querySelector<HTMLElement>(".ebi-editor-fallback");
  const theme = matchMedia("(prefers-color-scheme: dark)");
  const options = { signal };
  let surface: EditorCanvas | undefined;
  let committedSource = model.source;
  let composing = false;
  let frame = 0;
  let hoverTimer = 0;

  function hideHover() {
    clearTimeout(hoverTimer);
    popup.hidden = true;
    popup.removeAttribute("aria-label");
  }

  function showHover(x: number, y: number) {
    const content = model.hover(x, y);
    if (!content) return;
    const [runs, documentation, diagnostic, label] = content;
    popup.replaceChildren();
    if (runs.length) {
      const signature = document.createElement("pre");
      for (const [kind, text] of runs) {
        const token = document.createElement("span");
        if (kind) token.className = "syntax-" + kind;
        token.textContent = text;
        signature.append(token);
      }
      popup.append(signature);
    }
    for (const entry of [diagnostic, [documentation, ""]]) {
      const [text, kind] = entry ?? [];
      if (!text) continue;
      const detail = document.createElement("p");
      if (kind) detail.className = "syntax-" + kind;
      detail.textContent = text;
      popup.append(detail);
    }
    popup.hidden = false;
    popup.setAttribute("aria-label", label);
    popup.style.left = Math.max(0, Math.min(x, editor.clientWidth - popup.offsetWidth)) + "px";
    popup.style.top = (y + editorRowHeight + popup.offsetHeight < innerHeight - editor.getBoundingClientRect().top
      ? y + editorRowHeight : y - popup.offsetHeight - 4) + "px";
  }

  let edit: EditContextBridge | undefined;
  if ("EditContext" in window) {
    const EditContext = window.EditContext as new (options: { text: string }) => EditContextBridge;
    edit = new EditContext({ text: model.source });
    (canvas as HTMLCanvasElement & { editContext: EditContextBridge }).editContext = edit;
  }

  function dispose() {
    cancelAnimationFrame(frame);
    frame = 0;
    hideHover();
    surface?.free();
    surface = undefined;
  }

  function unavailable(error: unknown) {
    dispose();
    if (signal.aborted || !canvas.parentElement) return;
    const source = document.createElement("textarea");
    source.className = "ebi-editor-fallback";
    source.setAttribute("aria-label", "Source");
    source.spellcheck = false;
    if (composing) model.commit_composition();
    model.command("dismiss", false, false);
    source.value = model.source;
    source.addEventListener("input", () => {
      model.replace(0, model.source.length, source.value, false);
      onSourceChange();
    }, options);
    source.title = describe(error);
    fallback?.remove();
    canvas.replaceWith(source);
    console.warn("Ebi editor unavailable", error);
  }

  function draw() {
    if (!surface || signal.aborted) return;
    if (!composing && committedSource !== model.source) {
      committedSource = model.source;
      editor.style.setProperty("--ebi-editor-height", editorHeight(committedSource.split("\n").length) + "px");
      onSourceChange();
    }
    // EditContext needs the current selection before the next input event.
    if (edit) {
      const value = model.input_text();
      if (edit.text !== value) edit.updateText(0, edit.text.length, value);
      const [a, b] = model.selection();
      edit.updateSelection(Math.min(a, b), Math.max(a, b));
    }
    if (!frame) frame = requestAnimationFrame(paint);
  }

  function paint() {
    frame = 0;
    const { clientWidth: width, clientHeight: height } = canvas;
    if (!surface || !width || !height) return;
    const scale = inlinePixelScale(width, height);
    try {
      const [x, y, w, h, animating] = surface.draw(model, Math.floor(width * scale), Math.floor(height * scale), scale, theme.matches);
      if (animating) draw();
      if (canvas.textContent !== committedSource) canvas.textContent = committedSource;
      if (edit) {
        const bounds = canvas.getBoundingClientRect();
        edit.updateControlBounds(bounds);
        edit.updateSelectionBounds(new DOMRect(bounds.x + x, bounds.y + y, w, h));
      }
    } catch (error) {
      unavailable(error);
    }
  }

  function replace(text: string, typing = false) {
    const [anchor, caret] = model.selection();
    model.replace(anchor, caret, text, typing);
    draw();
  }

  edit?.addEventListener("textupdate", (event) => {
    const update = event as TextUpdate;
    if (composing) {
      model.compose(update.updateRangeStart, update.updateRangeEnd, update.text, update.selectionStart, update.selectionEnd);
    } else {
      const typing = Array.from(update.text).length === 1 && !/[\r\n]/.test(update.text);
      model.replace(update.updateRangeStart, update.updateRangeEnd, update.text, typing);
    }
    draw();
  }, options);
  edit?.addEventListener("compositionstart", () => { composing = true; }, options);
  edit?.addEventListener("compositionend", () => {
    composing = false;
    model.commit_composition();
    draw();
  }, options);
  edit?.addEventListener("characterboundsupdate", (event) => {
    const { rangeStart, rangeEnd } = event as Event & { rangeStart: number; rangeEnd: number };
    const bounds = canvas.getBoundingClientRect();
    const rects = model.input_bounds(rangeStart, rangeEnd);
    const cells = Array.from({ length: rangeEnd - rangeStart }, (_, i) =>
      new DOMRect(bounds.x + rects[i*4], bounds.y + rects[i*4+1], rects[i*4+2], rects[i*4+3]));
    edit!.updateCharacterBounds(rangeStart, cells);
  }, options);

  canvas.addEventListener("focus", () => { model.focus(true); draw(); }, options);
  canvas.addEventListener("blur", () => { model.focus(false); draw(); }, options);
  canvas.addEventListener("keydown", (event) => {
    if (event.key === "Control" || event.key === "Meta") return;
    hideHover();
    const control = controlPressed(event);
    const key = event.key;
    const format = control && !event.altKey && !event.shiftKey && key.toLowerCase() === "s";
    if (format) event.preventDefault();
    if (event.isComposing || composing) return;
    if (model.shortcut(JSON.stringify({ key, ...modifiers(event) }))) {
      event.preventDefault();
      draw();
      return;
    }
    const actions: Record<string, string> = {
      ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down",
      Home: "home", End: "end", Backspace: "backspace", Delete: "delete",
      Enter: "newline", Tab: "tab", Escape: "dismiss",
    };
    let action = actions[key];
    if (control) {
      action = ({ a: "all", z: event.shiftKey ? "redo" : "undo", y: "redo", "/": "comment", " ": "complete" } as Record<string, string>)[key.toLowerCase()] ?? action;
    }
    if (format) action = "format";
    if (event.altKey && !control && event.code === "KeyZ") action = "toggle-wrap";
    if (key === "Tab" && event.shiftKey) return;
    if (action && model.command(action, event.shiftKey, control || event.altKey)) {
      event.preventDefault();
      draw();
    } else if (!edit && !control && !event.altKey && Array.from(key).length === 1) {
      event.preventDefault();
      replace(key, true);
    }
  }, options);
  for (const action of ["copy", "cut", "paste"] as const) {
    document.addEventListener(action, (event) => {
      if (document.activeElement !== canvas) return;
      model.clipboard(event);
      draw();
    }, options);
  }

  for (const type of ["pointerdown", "pointermove", "pointerup", "pointercancel", "pointerleave"] as const) {
    canvas.addEventListener(type, (event) => {
      if (!surface || !event.isPrimary) return;
      if (type === "pointerdown") {
        if (event.button !== 0) return;
        event.preventDefault();
        canvas.focus({ preventScroll: true });
        canvas.setPointerCapture(event.pointerId);
      }
      const bounds = canvas.getBoundingClientRect();
      const x = event.clientX - bounds.left;
      const y = event.clientY - bounds.top;
      if (model.pointer(type, JSON.stringify({
        id: event.pointerId, x, y, touch: event.pointerType === "touch", time: event.timeStamp, ...modifiers(event),
      }))) draw();
      if (type === "pointerleave") {
        clearTimeout(hoverTimer);
        hoverTimer = window.setTimeout(hideHover, 180);
      } else {
        hideHover();
        if (type === "pointermove" && !event.buttons && event.pointerType !== "touch") {
          hoverTimer = window.setTimeout(() => showHover(x, y), 400);
        }
      }
    }, options);
  }
  popup.addEventListener("pointerenter", () => clearTimeout(hoverTimer), options);
  popup.addEventListener("pointerleave", hideHover, options);
  canvas.addEventListener("wheel", event => {
    if (event.ctrlKey || !surface) return;
    const unit = event.deltaMode === 1 ? editorRowHeight : event.deltaMode === 2 ? canvas.clientHeight : 1;
    if (model.scroll(event.deltaX * unit, event.deltaY * unit)) {
      event.preventDefault();
      hideHover();
      draw();
    }
  }, { signal, passive: false });

  canvas.addEventListener("webglcontextlost", () => unavailable(new Error("WebGL context lost")), options);
  const observer = new ResizeObserver(draw);
  observer.observe(canvas);
  theme.addEventListener("change", draw, options);
  signal.addEventListener("abort", () => { observer.disconnect(); dispose(); }, { once: true });
  void createGpu().then(async gpu => {
    if (signal.aborted) return;
    const attached = await gpu.attach(canvas);
    if (signal.aborted) { attached.free(); return; }
    surface = attached;
    const hadFocus = document.activeElement === fallback;
    if (fallback) {
      model.scroll(fallback.scrollLeft, fallback.scrollTop);
      fallback.hidden = true;
    }
    canvas.hidden = false;
    canvas.inert = false;
    if (hadFocus) canvas.focus({ preventScroll: true });
    draw();
  }).catch(unavailable);

  return (error?: { range: [number, number]; message: string }) => {
    model.set_preview_error(JSON.stringify(error ? [{ start: error.range[0], end: error.range[1] }, error.message] : null));
    draw();
  };
}
