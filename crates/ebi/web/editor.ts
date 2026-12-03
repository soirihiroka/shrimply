import { editorInset as inset, editorRowHeight as rowHeight } from "./playground-markup";

const completionIcons = {
  Element: "M6 4 2 8l4 4m4-8 4 4-4 4",
  Function: "M3 13h2c1 0 1.5-.5 1.8-2l1.4-6C8.5 3.5 9 3 10 3h2M4 7h7",
  Type: "m8 2 6 6-6 6-6-6Z",
  Variable: "M4 3 2 8l2 5m8-10 2 5-2 5M6 10l4-4m-4 0 4 4",
  Constant: "M4 7h8v6H4zM6 7V5a2 2 0 0 1 4 0v2",
  Keyword: "M4 3h8v11l-4-3-4 3Z",
  Module: "M2 5h5l1.5 1.5H14v6H2Z",
};
type CompletionKind = keyof typeof completionIcons;

export type EditorModel = {
  source: string;
  highlights(): [kind: string, text: string][];
  focus(focused: boolean): void;
  selection(): Uint32Array;
  clipboard(event: ClipboardEvent): void;
  hover(offset: number): string[];
  move_caret(offset: number, extend: boolean): void;
  pointer_press(event: PointerEvent, offset: number): void;
  pointer_drag(event: PointerEvent, offset: number): void;
  replace(start: number, end: number, text: string, typing: boolean): void;
  compose(start: number, end: number, text: string, anchor: number, caret: number): void;
  commit_composition(): void;
  command(action: string, extend: boolean, byWord: boolean, vertical?: number): boolean;
  completions(): [] | [number, ...[string, CompletionKind][]];
  accept_completion(index: number): void;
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

export function connectEditor(canvas: HTMLCanvasElement, menu: HTMLElement, model: EditorModel, signal: AbortSignal, onSourceChange: (source: string) => void) {
  const context = canvas.getContext("2d")!;
  const theme = matchMedia("(prefers-color-scheme: dark)");
  const segmenter = new Intl.Segmenter();
  const maxRows = 5;
  const colors = new Map<string, string>();
  const colorProbe = document.createElement("span");
  colorProbe.hidden = true;
  const tooltip = document.createElement("div");
  const signature = document.createElement("code");
  const documentation = document.createElement("p");
  tooltip.className = "ebi-hover";
  tooltip.setAttribute("role", "tooltip");
  tooltip.hidden = true;
  tooltip.append(signature, documentation);
  canvas.parentElement!.append(colorProbe, tooltip);
  let hoverTimer = 0;

  function hideHover() {
    clearTimeout(hoverTimer);
    tooltip.hidden = true;
  }

  function showNear(popup: HTMLElement, x: number, y: number, line: number) {
    const below = y + line + 4;
    popup.style.left = Math.max(0, Math.min(x, canvas.clientWidth - popup.offsetWidth)) + "px";
    popup.style.top = (below + popup.offsetHeight <= canvas.clientHeight
      ? below
      : Math.max(0, y - popup.offsetHeight - 4)) + "px";
  }

  let edit: EditContextBridge | undefined;
  if ("EditContext" in window) {
    const EditContext = window.EditContext as new (options: { text: string }) => EditContextBridge;
    edit = new EditContext({ text: model.source });
    (canvas as HTMLCanvasElement & { editContext: EditContextBridge }).editContext = edit;
  }

  let composing = false;
  let committedSource = model.source;
  let source = "";
  let lines = [""];
  let starts = [0];
  let rows: [string, string][][] = [];
  let top = 0;
  let left = 0;

  function syncText() {
    const value = model.source;
    if (value !== source || !rows.length) {
      source = value;
      lines = value.split("\n");
      let start = 0;
      starts = lines.map((line) => {
        const offset = start;
        start += line.length + 1;
        return offset;
      });
      rows = [[]];
      for (const [kind, text] of model.highlights()) {
        const parts = text.split("\n");
        parts.forEach((part, index) => {
          if (index > 0) rows.push([]);
          if (part) rows.at(-1)!.push([kind, part]);
        });
      }
      canvas.textContent = source;
    }
    if (!composing && source !== committedSource) {
      committedSource = source;
      onSourceChange(source);
    }
  }

  function syntaxColor(kind: string) {
    if (!colors.has(kind)) {
      colorProbe.className = kind ? "syntax-" + kind : "";
      colors.set(kind, getComputedStyle(colorProbe).color);
    }
    return colors.get(kind)!;
  }

  function textWidth(text: string) {
    return context.measureText(text.replaceAll("\t", "    ")).width;
  }

  function position(offset: number) {
    const row = starts.findLastIndex((start) => start <= offset);
    return { row, x: textWidth(lines[row].slice(0, offset - starts[row])) };
  }

  function offsetAt(row: number, x: number) {
    const index = Math.min(lines.length - 1, Math.max(0, row));
    let previous = 0;
    for (const { segment, index: start } of segmenter.segment(lines[index])) {
      const next = previous + textWidth(segment);
      if (x < (previous + next) / 2) return starts[index] + start;
      previous = next;
    }
    return starts[index] + lines[index].length;
  }

  function draw(reveal = false) {
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    if (signal.aborted || !width || !height) return;
    syncText();
    const ratio = devicePixelRatio;
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.font = "14px ui-monospace, monospace";
    context.textBaseline = "middle";
    context.clearRect(0, 0, width, height);

    const [anchor, cursor] = model.selection();
    const first = Math.min(anchor, cursor);
    const last = Math.max(anchor, cursor);
    const caret = position(cursor);
    if (reveal) {
      left = Math.min(left, caret.x);
      left = Math.max(left, caret.x - width + 2 * inset);
      top = Math.min(top, caret.row * rowHeight);
      top = Math.max(top, (caret.row + 1) * rowHeight - height + 2 * inset);
    }
    const maxTop = Math.max(0, rows.length * rowHeight + 2 * inset - height);
    const maxLeft = Math.max(0, lines.reduce((maximum, line) => Math.max(maximum, textWidth(line)), 0) + 2 * inset - width);
    top = Math.min(maxTop, Math.max(0, top));
    left = Math.min(maxLeft, Math.max(0, left));
    const focused = document.activeElement === canvas;

    const firstRow = Math.max(0, Math.floor(top / rowHeight));
    const lastRow = Math.min(rows.length, firstRow + Math.ceil(height / rowHeight) + 1);
    for (let i = firstRow; i < lastRow; i++) {
      const y = inset + i * rowHeight - top;
      const line = lines[i];
      const begin = starts[i];
      const end = begin + line.length;
      if (first < last && last > begin && first <= end) {
        const from = textWidth(line.slice(0, Math.max(0, first - begin)));
        const to = textWidth(line.slice(0, Math.min(line.length, last - begin)));
        context.fillStyle = syntaxColor("selection");
        context.fillRect(inset + from - left, y, Math.max(2, to - from), rowHeight);
      }
      let x = inset - left;
      for (const [kind, text] of rows[i]) {
        context.fillStyle = syntaxColor(kind);
        context.fillText(text.replaceAll("\t", "    "), x, y + rowHeight / 2);
        x += textWidth(text);
      }
    }

    const caretX = inset + caret.x - left;
    const caretY = inset + caret.row * rowHeight - top;
    if (focused) {
      context.fillStyle = syntaxColor("");
      context.fillRect(caretX, caretY + 3, 1.5, rowHeight - 6);
    }
    if (maxTop > 0) {
      const track = Math.max(18, height * height / (height + maxTop));
      context.fillStyle = syntaxColor("scroll-thumb");
      context.fillRect(width - 4, (height - track) * top / maxTop, 3, track);
    }

    if (edit) {
      if (edit.text !== source) edit.updateText(0, edit.text.length, source);
      edit.updateSelection(first, last);
      const bounds = canvas.getBoundingClientRect();
      edit.updateControlBounds(bounds);
      edit.updateSelectionBounds(new DOMRect(bounds.x + caretX, bounds.y + caretY, 1, rowHeight));
    }

    const [selected, ...items] = model.completions();
    menu.hidden = !focused || selected === undefined;
    if (!menu.hidden) {
      hideHover();
      const first = Math.max(0, selected! - maxRows + 1);
      menu.replaceChildren(...items.slice(first, first + maxRows).map(([label, kind], row) => {
        const button = document.createElement("button");
        const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
        const path = document.createElementNS(icon.namespaceURI, "path");
        const name = document.createElement("span");
        const category = document.createElement("span");
        button.type = "button";
        button.tabIndex = -1;
        button.dataset.index = String(first + row);
        button.setAttribute("aria-current", String(first + row === selected));
        button.setAttribute("aria-label", label + ", " + kind);
        icon.setAttribute("viewBox", "0 0 16 16");
        icon.setAttribute("aria-hidden", "true");
        path.setAttribute("d", completionIcons[kind]);
        icon.append(path);
        name.className = "ebi-completion-name";
        name.textContent = label;
        category.className = "ebi-completion-kind";
        category.textContent = kind;
        button.append(icon, name, category);
        return button;
      }));
      showNear(menu, caretX, caretY, rowHeight);
    }
  }

  function replace(text: string, typing = false) {
    const [anchor, caret] = model.selection();
    model.replace(anchor, caret, text, typing);
    draw(true);
  }

  const options = { signal };
  edit?.addEventListener("textupdate", (event) => {
    const update = event as TextUpdate;
    if (composing) {
      model.compose(update.updateRangeStart, update.updateRangeEnd, update.text, update.selectionStart, update.selectionEnd);
    } else {
      const typing = Array.from(update.text).length === 1 && !/[\r\n]/.test(update.text);
      model.replace(update.updateRangeStart, update.updateRangeEnd, update.text, typing);
    }
    draw(true);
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
    const cells = Array.from({ length: rangeEnd - rangeStart }, (_, index) => {
      const offset = rangeStart + index;
      const { row, x } = position(offset);
      return new DOMRect(bounds.x + inset + x - left, bounds.y + inset + row * rowHeight - top,
        textWidth(source.slice(offset, offset + 1)), rowHeight);
    });
    edit!.updateCharacterBounds(rangeStart, cells);
  }, options);

  canvas.addEventListener("focus", () => { model.focus(true); draw(); }, options);
  canvas.addEventListener("blur", () => { model.focus(false); draw(); }, options);
  canvas.addEventListener("keydown", (event) => {
    hideHover();
    if (event.isComposing || composing) return;
    const control = event.ctrlKey || event.metaKey;
    const key = event.key;
    const actions: Record<string, string> = {
      ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down",
      Home: "home", End: "end", Backspace: "backspace", Delete: "delete",
      Enter: "newline", Tab: "tab", Escape: "dismiss",
    };
    let action = actions[key];
    if (control) {
      action = ({ a: "all", z: event.shiftKey ? "redo" : "undo", y: "redo", "/": "comment", " ": "complete" } as Record<string, string>)[key.toLowerCase()] ?? action;
    }
    if (key === "Tab" && event.shiftKey) return;
    let vertical: number | undefined;
    if (action === "up" || action === "down") {
      const caret = position(model.selection()[1]);
      vertical = offsetAt(caret.row + (action === "up" ? -1 : 1), caret.x);
    }
    if (action && model.command(action, event.shiftKey, control || event.altKey, vertical)) {
      event.preventDefault();
      draw(true);
    } else if (!edit && !control && !event.altKey && Array.from(key).length === 1) {
      event.preventDefault();
      replace(key, true);
    }
  }, options);
  for (const action of ["copy", "cut", "paste"] as const) {
    document.addEventListener(action, (event) => {
      if (document.activeElement !== canvas) return;
      model.clipboard(event);
      draw(true);
    }, options);
  }

  function pointerOffset(event: MouseEvent) {
    const bounds = canvas.getBoundingClientRect();
    return offsetAt(Math.floor((event.clientY - bounds.y - inset + top) / rowHeight), event.clientX - bounds.x - inset + left);
  }
  canvas.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    hideHover();
    event.preventDefault();
    canvas.focus();
    canvas.setPointerCapture(event.pointerId);
    model.pointer_press(event, pointerOffset(event));
    draw(true);
  }, options);
  canvas.addEventListener("pointermove", (event) => {
    if (canvas.hasPointerCapture(event.pointerId)) {
      model.pointer_drag(event, pointerOffset(event));
      draw(true);
      return;
    }
    hideHover();
    if (event.pointerType === "touch" || !menu.hidden) return;
    const offset = pointerOffset(event);
    const { row, x } = position(offset);
    if (event.offsetX < inset - left || event.offsetX > inset - left + textWidth(lines[row])) return;
    hoverTimer = window.setTimeout(() => {
      const [label, description] = model.hover(offset);
      if (!label) return;
      signature.textContent = label;
      documentation.textContent = description;
      documentation.hidden = !description;
      tooltip.hidden = false;
      showNear(tooltip, inset + x - left, inset + row * rowHeight - top, rowHeight);
    }, 420);
  }, options);
  canvas.addEventListener("pointerleave", hideHover, options);
  canvas.addEventListener("wheel", (event) => {
    hideHover();
    const oldTop = top;
    const oldLeft = left;
    const unit = event.deltaMode === 1 ? rowHeight : event.deltaMode === 2 ? canvas.clientHeight : 1;
    top += unit * event.deltaY;
    left += unit * event.deltaX;
    draw();
    if (top !== oldTop || left !== oldLeft) event.preventDefault();
  }, { signal, passive: false });
  menu.addEventListener("pointerdown", (event) => { event.preventDefault(); }, options);
  menu.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLButtonElement>("button[data-index]");
    if (!button) return;
    model.accept_completion(Number(button.dataset.index));
    canvas.focus();
    draw(true);
  }, options);

  const observer = new ResizeObserver(() => draw());
  observer.observe(canvas);
  theme.addEventListener("change", () => { colors.clear(); draw(); }, options);
  signal.addEventListener("abort", () => { hideHover(); observer.disconnect(); colorProbe.remove(); }, { once: true });
  draw();
}
