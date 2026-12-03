import { editorInset as inset, editorRowHeight as rowHeight } from "./playground-markup";
const graphemes = new Intl.Segmenter();
const minDiagnosticWidth = 2;
type Run = [kind: string, text: string];
type VisualRow = { start: number; end: number; hardBreak: boolean; runs: Run[] };
type Hit = { row: number; offset: number };
type Severity = "error" | "warning" | "unused";
type Diagnostic = [start: number, end: number, kind: Severity];
type TextRange = { start: number; end: number };
type CaretHighlights = {
  guides: { indent: TextRange; body: TextRange }[];
  active_guide: number | null;
  brackets: TextRange[] | null;
  occurrences: TextRange[];
};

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
  word_wrap: boolean;
  highlights(): Run[];
  diagnostics(): Diagnostic[];
  caret_highlights(): string;
  visual_line_ends(width: number, measure: (text: string) => number): Uint32Array;
  focus(focused: boolean): void;
  selection(): Uint32Array;
  clipboard(event: ClipboardEvent): void;
  attach_popup(canvas: HTMLCanvasElement, player: unknown): void;
  hover(json: string): boolean;
  set_preview_error(json: string): void;
  move_caret(offset: number, extend: boolean): void;
  pointer_down(json: string): boolean;
  pointer_move(json: string): boolean;
  pointer_up(json: string): boolean;
  pointer_cancel(json: string): void;
  pointer_long_press(json: string): boolean;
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
  const scroller = canvas.parentElement!;
  const editor = scroller.parentElement!;
  const theme = matchMedia("(prefers-color-scheme: dark)");
  const maxRows = 5;
  const colors = new Map<string, string>();
  const colorProbe = document.createElement("span");
  colorProbe.hidden = true;
  editor.append(colorProbe);
  let hoverTimer = 0;
  let caretHighlights: CaretHighlights | undefined;
  let highlightSelection = "";
  let hovered: Hit | undefined;

  function hideHover() {
    clearTimeout(hoverTimer);
    hoverTimer = 0;
    if (hovered && !signal.aborted) model.hover("null");
    hovered = undefined;
  }

  function showHover(hit: Hit, retry = true) {
    hoverTimer = 0;
    const { row, x } = position(hit.offset, hit);
    const y = inset + row * rowHeight - scroller.scrollTop;
    const top = editor.getBoundingClientRect().y;
    const presented = model.hover(JSON.stringify({
      offset: hit.offset,
      anchor: [inset + x - scroller.scrollLeft, y, y + rowHeight],
      width: editor.clientWidth,
      vertical: [-top, innerHeight - top],
      scale: devicePixelRatio,
      dark: theme.matches,
    }));
    if (!presented && retry) requestAnimationFrame(() => {
      if (hovered === hit && !signal.aborted) showHover(hit, false);
    });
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
  let layoutWidth = 0;
  let wordWrap = true;
  let rows: VisualRow[] = [];
  let diagnostics: Diagnostic[] = [];
  let caretHit: Hit | undefined;

  function syncText(width: number) {
    const value = model.source;
    if (value !== source || width !== layoutWidth || wordWrap !== model.word_wrap) {
      hideHover();
      if (value !== source) canvas.textContent = value;
      source = value;
      caretHighlights = undefined;
      layoutWidth = width;
      wordWrap = model.word_wrap;
      caretHit = undefined;
      diagnostics = model.diagnostics();
      let offset = 0;
      const styles = model.highlights().map(([kind, text]) => {
        const start = offset;
        offset += text.length;
        return { kind, start, end: offset };
      });
      let start = 0;
      let style = 0;
      rows = Array.from(model.visual_line_ends(Math.max(1, width - 2 * inset), textWidth), (end) => {
        const hardBreak = source[end] === "\n";
        const row: VisualRow = { start, end, hardBreak, runs: [] };
        while (styles[style]?.end <= start) style++;
        for (let i = style; styles[i]?.start < end; i++) {
          const span = styles[i];
          row.runs.push([span.kind, source.slice(Math.max(start, span.start), Math.min(end, span.end))]);
        }
        start = end + Number(hardBreak);
        return row;
      });
      const contentWidth = rows.reduce((max, { start, end }) =>
        Math.max(max, textWidth(source.slice(start, end))), 0);
      scroller.style.setProperty("--ebi-content-width", Math.ceil(2 * inset + contentWidth) + "px");
      scroller.style.setProperty("--ebi-content-height", 2 * inset + rows.length * rowHeight + "px");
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

  function position(offset: number, hint?: Hit) {
    let row = rows.findLastIndex(({ start }) => start <= offset);
    if (hint?.offset === offset && hint.row === row - 1 && rows[hint.row].end === offset) row--;
    return { row, x: textWidth(source.slice(rows[row].start, offset)) };
  }

  function offsetAt(row: number, x: number, glyph = false) {
    const index = Math.min(rows.length - 1, Math.max(0, row));
    const { start, end } = rows[index];
    let previous = 0;
    for (const { segment, index: offset } of graphemes.segment(source.slice(start, end))) {
      const next = previous + textWidth(segment);
      if (x < (glyph ? next : (previous + next) / 2)) return { row: index, offset: start + offset };
      previous = next;
    }
    return { row: index, offset: end };
  }

  function draw(reveal = false) {
    const width = scroller.clientWidth;
    const height = scroller.clientHeight;
    if (canvas.clientHeight !== height) canvas.style.height = height + "px";
    if (signal.aborted || !width || !height) return;
    const ratio = devicePixelRatio;
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.font = "14px ui-monospace, monospace";
    context.textBaseline = "middle";
    syncText(width);
    context.clearRect(0, 0, width, height);

    const [anchor, cursor] = model.selection();
    const first = Math.min(anchor, cursor);
    const last = Math.max(anchor, cursor);
    const caret = position(cursor, caretHit);
    if (reveal) {
      scroller.scrollLeft = Math.max(
        Math.min(scroller.scrollLeft, caret.x),
        caret.x + 2 * inset - width,
      );
      scroller.scrollTop = Math.max(
        Math.min(scroller.scrollTop, caret.row * rowHeight),
        (caret.row + 1) * rowHeight - height + 2 * inset,
      );
    }
    const top = scroller.scrollTop;
    const scrollLeft = scroller.scrollLeft;
    const focused = document.activeElement === canvas;
    const highlightState = `${anchor}/${cursor}/${focused}`;
    if (!caretHighlights || highlightSelection !== highlightState) {
      caretHighlights = JSON.parse(model.caret_highlights()) as CaretHighlights;
      highlightSelection = highlightState;
    }
    if (focused) {
      context.fillStyle = syntaxColor("current-line");
      context.fillRect(0, inset + caret.row * rowHeight - top, width, rowHeight);
    }

    const firstRow = Math.max(0, Math.floor(top / rowHeight));
    const lastRow = Math.min(rows.length, firstRow + Math.ceil(height / rowHeight) + 1);
    for (const [index, { indent, body }] of caretHighlights.guides.entries()) {
      if (body.end <= rows[firstRow]?.start || body.start > rows[lastRow - 1]?.end) continue;
      const first = position(body.start).row;
      const last = position(body.end - 1).row;
      const x = inset + textWidth(source.slice(indent.start, indent.end)) - scrollLeft;
      context.fillStyle = syntaxColor(index === caretHighlights.active_guide ? "active-guide" : "guide");
      context.fillRect(x, inset + first * rowHeight - top, 1, (last - first + 1) * rowHeight);
    }
    const underlines = diagnostics.filter(([, , kind]) => kind !== "unused");
    for (let i = firstRow; i < lastRow; i++) {
      const y = inset + i * rowHeight - top;
      const { start, end, hardBreak, runs } = rows[i];
      for (const [ranges, outline] of [[caretHighlights.occurrences, false], [caretHighlights.brackets ?? [], true]] as const) {
        context.fillStyle = syntaxColor("occurrence");
        context.strokeStyle = syntaxColor("bracket");
        context.lineWidth = 1;
        for (const range of ranges) {
          if (range.start >= end || range.end <= start) continue;
          const left = textWidth(source.slice(start, Math.max(start, range.start)));
          const right = textWidth(source.slice(start, Math.min(end, range.end)));
          const x = inset + left - scrollLeft;
          if (outline) context.strokeRect(x + 0.5, y + 1.5, Math.max(1, right - left - 1), rowHeight - 3);
          else context.fillRect(x, y, right - left, rowHeight);
        }
      }
      if (first < last && last > start && (first < end || hardBreak && first === end)) {
        const from = textWidth(source.slice(start, Math.max(first, start)));
        const to = textWidth(source.slice(start, Math.min(last, end)));
        context.fillStyle = syntaxColor("selection");
        context.fillRect(inset + from - scrollLeft, y, Math.max(2, to - from), rowHeight);
      }
      let x = inset - scrollLeft;
      for (const [kind, text] of runs) {
        context.fillStyle = syntaxColor(kind);
        context.fillText(text.replaceAll("\t", "    "), x, y + rowHeight / 2);
        x += textWidth(text);
      }
      for (const [from, to, kind] of underlines) {
        if (from >= end && !(hardBreak && from === end) || to <= start) continue;
        const left = textWidth(source.slice(start, Math.max(start, from)));
        const right = textWidth(source.slice(start, Math.min(end, to)));
        context.fillStyle = syntaxColor(kind);
        context.fillRect(inset + left - scrollLeft, y + rowHeight - 2, Math.max(minDiagnosticWidth, right - left), 1.5);
      }
    }

    const caretX = inset + caret.x - scrollLeft;
    const caretY = inset + caret.row * rowHeight - top;
    if (focused) {
      context.fillStyle = syntaxColor("");
      context.fillRect(caretX, caretY + 3, 1.5, rowHeight - 6);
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
      return new DOMRect(bounds.x + inset + x - scroller.scrollLeft, bounds.y + inset + row * rowHeight - scroller.scrollTop,
        textWidth(source.slice(offset, offset + 1)), rowHeight);
    });
    edit!.updateCharacterBounds(rangeStart, cells);
  }, options);

  canvas.addEventListener("focus", () => { model.focus(true); draw(); }, options);
  canvas.addEventListener("blur", () => { model.focus(false); draw(); }, options);
  canvas.addEventListener("keydown", (event) => {
    hideHover();
    const control = event.ctrlKey || event.metaKey;
    const key = event.key;
    const format = control && !event.altKey && !event.shiftKey && key.toLowerCase() === "s";
    if (format) event.preventDefault();
    if (event.isComposing || composing) return;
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
    let vertical: number | undefined;
    if (action === "up" || action === "down") {
      const caret = position(model.selection()[1], caretHit);
      caretHit = offsetAt(caret.row + (action === "up" ? -1 : 1), caret.x);
      vertical = caretHit.offset;
    } else {
      caretHit = undefined;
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

  function pointerPosition(event: PointerEvent) {
    const bounds = canvas.getBoundingClientRect();
    return {
      row: Math.floor((event.clientY - bounds.y - inset + scroller.scrollTop) / rowHeight),
      x: event.clientX - bounds.x - inset + scroller.scrollLeft,
    };
  }
  function pointerHit(event: PointerEvent) {
    const { row, x } = pointerPosition(event);
    return offsetAt(row, x);
  }
  function pointerInput(event: PointerEvent, hit?: Hit) {
    return JSON.stringify({
      id: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      touch: event.pointerType === "touch",
      time: event.timeStamp,
      extend: event.shiftKey,
      offset: hit?.offset,
    });
  }
  function revealPointer(hit: Hit) {
    canvas.focus();
    caretHit = hit;
    draw(true);
  }
  canvas.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || !event.isPrimary) return;
    hideHover();
    event.preventDefault();
    const hit = pointerHit(event);
    if (model.pointer_down(pointerInput(event, hit))) {
      canvas.setPointerCapture(event.pointerId);
      revealPointer(hit);
    }
  }, options);
  canvas.addEventListener("pointermove", (event) => {
    const { row, x } = pointerPosition(event);
    const hit = offsetAt(row, x);
    if (model.pointer_move(pointerInput(event, hit))) {
      caretHit = hit;
      draw(true);
      return;
    }
    const line = rows[row];
    if (event.pointerType === "touch" || !line || x < 0 || x >= textWidth(source.slice(line.start, line.end)) + (line.hardBreak ? minDiagnosticWidth : 0)) {
      hideHover();
      return;
    }
    const glyph = offsetAt(row, x, true);
    if (hovered?.offset === glyph.offset) return;
    hideHover();
    hovered = glyph;
    hoverTimer = window.setTimeout(() => showHover(glyph), 420);
  }, options);
  canvas.addEventListener("pointerup", (event) => {
    const hit = pointerHit(event);
    if (model.pointer_up(pointerInput(event, hit))) revealPointer(hit);
  }, options);
  for (const type of ["pointercancel", "lostpointercapture"] as const) {
    canvas.addEventListener(type, (event) => model.pointer_cancel(pointerInput(event)), options);
  }
  canvas.addEventListener("contextmenu", (event) => {
    if (!(event instanceof PointerEvent) || event.pointerType !== "touch") return;
    event.preventDefault();
    const hit = pointerHit(event);
    if (model.pointer_long_press(pointerInput(event, hit))) revealPointer(hit);
  }, options);
  canvas.addEventListener("pointerleave", hideHover, options);
  scroller.addEventListener("scroll", () => {
    hideHover();
    draw();
  }, options);
  menu.addEventListener("pointerdown", (event) => { event.preventDefault(); }, options);
  menu.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLButtonElement>("button[data-index]");
    if (!button) return;
    model.accept_completion(Number(button.dataset.index));
    canvas.focus();
    draw(true);
  }, options);

  const observer = new ResizeObserver(() => draw(document.activeElement === canvas));
  observer.observe(scroller);
  theme.addEventListener("change", () => {
    colors.clear();
    draw();
    if (hovered && !hoverTimer) showHover(hovered);
  }, options);
  signal.addEventListener("abort", () => { hideHover(); observer.disconnect(); colorProbe.remove(); }, { once: true });
  draw();
  return (error?: { range: [number, number]; message: string }) => {
    model.set_preview_error(JSON.stringify(error ? [{ start: error.range[0], end: error.range[1] }, error.message] : null));
    diagnostics = model.diagnostics();
    draw();
    if (hovered && !hoverTimer) showHover(hovered);
  };
}
