import { editorHeight, editorInset as inset, editorRowHeight as rowHeight } from "./playground-markup";
const graphemes = new Intl.Segmenter();
const isMac = navigator.platform.startsWith("Mac");
const minDiagnosticWidth = 2;
const editorFont = "14px ui-monospace, monospace";
const foldWidth = 16;
const controlPressed = ({ ctrlKey, metaKey }: KeyboardEvent | PointerEvent) => ctrlKey || (isMac && metaKey);
const modifiers = (event: KeyboardEvent | PointerEvent) => ({
  control: controlPressed(event),
  shift: event.shiftKey,
  alt: event.altKey,
  meta: event.metaKey,
});
type Run = [kind: string, text: string];
type GutterLine = { number: number; folded: boolean | null };
type VisualRow = { start: number; end: number; hardBreak: boolean; runs: Run[]; gutter?: GutterLine };
type Hit = { row: number; offset: number; visual?: number };
type Severity = "error" | "warning" | "unused";
type Diagnostic = [start: number, end: number, kind: Severity];
type TextRange = { start: number; end: number };
type FindFocus = "unchanged" | "query" | "editor";
type FindControl = {
  kind: string;
  label: string;
  symbol: string;
  bounds: [number, number, number, number];
  pressed: boolean | null;
  enabled: boolean;
};
type FindPanel = {
  height: number;
  controls: FindControl[];
  state: { query: string; invalid_pattern: boolean; status: string };
};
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
  revision: bigint;
  highlights(): Run[];
  diagnostics(): Diagnostic[];
  display_offset(offset: number, after: boolean): number;
  source_offset(offset: number): number;
  gutter_lines(): string;
  toggle_fold_at_line(line: number): boolean;
  selection_drag_delta(point: Float32Array, viewport: Float32Array, milliseconds: number): Float32Array;
  inlay_color(dark: boolean): string;
  scrollbars(json: string): string;
  caret_highlights(): string;
  find_action(json: string): string;
  find_panel(width: number): string;
  find_marks(start: number, end: number): Uint32Array;
  visual_line_ends(width: number, measure: (text: string) => number): Uint32Array;
  focus(focused: boolean): void;
  selection(): Uint32Array;
  clipboard(event: ClipboardEvent): void;
  shortcut(json: string): boolean;
  hover(offset: number): [Run[], string, [string, Severity] | null, string] | null;
  definition_link(offset: number): Uint32Array | undefined;
  set_preview_error(json: string): void;
  move_caret(offset: number, extend: boolean): void;
  pointer_down(json: string): boolean;
  pointer_move(json: string): boolean;
  pointer_up(json: string): boolean;
  pointer_is_tap(json: string): boolean;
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
  const viewport = canvas.parentElement!;
  const scroller = viewport.parentElement!;
  const editor = scroller.parentElement!;
  const lineNumbers = editor.hasAttribute("data-line-numbers");
  const foldControls = editor.hasAttribute("data-fold-controls");
  const popup = editor.querySelector<HTMLElement>(".ebi-hover")!;
  const options = { signal };
  const findBar = document.createElement("div");
  findBar.className = "ebi-find";
  findBar.setAttribute("role", "search");
  findBar.setAttribute("aria-label", "Find in editor");
  findBar.hidden = true;
  editor.insertBefore(findBar, scroller);
  const query = document.createElement("input");
  query.type = "search";
  query.spellcheck = false;
  const findOutput = document.createElement("output");
  findOutput.setAttribute("aria-live", "polite");
  const controls = new Map<string, HTMLElement>([["query", query], ["status", findOutput]]);
  function showFind() {
    const width = Math.max(1, editor.clientWidth - (editor.querySelector(".copy-code") ? 42 : 0));
    const panel = JSON.parse(model.find_panel(width)) as FindPanel | null;
    findBar.hidden = !panel;
    if (!panel) return;
    const { state } = panel;
    findBar.style.height = panel.height + "px";
    for (const {kind, label, symbol, bounds: [left, top, width, height], pressed, enabled} of panel.controls) {
      let element = controls.get(kind);
      if (!element) {
        const button = document.createElement("button");
        button.type = "button";
        button.textContent = symbol;
        button.title = label;
        button.addEventListener("click", () => find({action: "activate", control: kind}), options);
        controls.set(kind, button);
        element = button;
      }
      if (!element.parentElement) {
        if (label) element.setAttribute("aria-label", label);
        findBar.append(element);
      }
      Object.assign(element.style, {
        left: left + "px", top: top + "px", width: width + "px", height: height + "px",
      });
      if (element instanceof HTMLButtonElement) {
        element.disabled = !enabled;
        if (pressed !== null) element.setAttribute("aria-pressed", String(pressed));
      }
      if (kind === "query") query.placeholder = label;
    }
    if (query.value !== state.query) query.value = state.query;
    query.setAttribute("aria-invalid", String(state.invalid_pattern));
    if (findOutput.textContent !== state.status) findOutput.textContent = state.status;
  }
  function find(action: object): boolean {
    const focus = JSON.parse(model.find_action(JSON.stringify(action))) as FindFocus | null;
    if (!focus) return false;
    hideHover();
    caretHit = undefined;
    showFind();
    if (focus === "query") { query.focus({preventScroll: true}); query.select(); }
    if (focus === "editor") canvas.focus({preventScroll: true});
    draw(true, false);
    return true;
  }
  query.addEventListener("input", () => find({action: "query", query: query.value}), options);
  findBar.addEventListener("keydown", event => {
    if (!event.isComposing && find({action: "key", key: event.key, ...modifiers(event), in_field: event.target === query})) {
      event.preventDefault();
    }
  }, options);
  const scrollOffsets = ["scrollLeft", "scrollTop"] as const;
  let restoreFocus: { id: number; input: HTMLInputElement } | undefined;
  const scrollbars = Array.from(viewport.querySelectorAll<HTMLElement>(".ebi-scrollbar"), (track, axis) => {
    const input = track.querySelector("input")!;
    let lastActivity = 0;
    let visibleSince = 0;
    let timer = 0;
    let hovering = false;
    const conceal = () => {
      clearTimeout(timer);
      if (signal.aborted || track.hidden || !track.hasAttribute("data-revealed") || hovering || input.matches(":active, :focus-visible")) return;
      // GtkScrolledWindow checks for expiration every 500 ms while the indicator is visible.
      const now = performance.now();
      const poll = 500;
      const nextCheck = visibleSince + Math.ceil((Math.max(now, lastActivity + 2000) - visibleSince) / poll) * poll;
      timer = window.setTimeout(() => track.removeAttribute("data-revealed"), nextCheck - now);
    };
    const reveal = (scrolled: boolean) => {
      if (track.hidden) return;
      const hidden = !track.hasAttribute("data-revealed");
      if (scrolled || hidden) lastActivity = performance.now();
      if (hidden) visibleSince = lastActivity;
      track.setAttribute("data-revealed", "");
      conceal();
    };
    track.addEventListener("pointerenter", (event) => {
      hovering = event.pointerType !== "touch";
      reveal(false);
    }, options);
    track.addEventListener("pointerleave", () => {
      hovering = false;
      track.removeAttribute("data-thumb-hover");
      conceal();
    }, options);
    track.addEventListener("pointermove", (event) => {
      if (!hovering) return;
      const thumb = track.firstElementChild!.getBoundingClientRect();
      const hover = event.clientX >= thumb.left - 8 && event.clientX <= thumb.right + 8
        && event.clientY >= thumb.top - 8 && event.clientY <= thumb.bottom + 8;
      track.toggleAttribute("data-thumb-hover", hover);
    }, options);
    input.addEventListener("focus", () => reveal(false), options);
    input.addEventListener("blur", conceal, options);
    for (const type of ["pointerup", "pointercancel"] as const) {
      window.addEventListener(type, () => queueMicrotask(conceal), options);
    }
    signal.addEventListener("abort", () => clearTimeout(timer), { once: true });
    input.addEventListener("input", () => { scroller[scrollOffsets[axis]] = input.valueAsNumber; }, options);
    input.addEventListener("pointerdown", event => {
      if (event.button === 0 && event.pointerType !== "touch" && document.activeElement === canvas) {
        restoreFocus = { id: event.pointerId, input };
      }
    }, options);
    return { track, input, reveal };
  });
  scroller.addEventListener("pointermove", (event) => {
    if (!event.buttons && event.pointerType !== "touch") {
      for (const bar of scrollbars) bar.reveal(false);
    }
  }, options);
  for (const type of ["pointerup", "pointercancel"] as const) {
    window.addEventListener(type, event => {
      if (restoreFocus?.id !== event.pointerId) return;
      if (document.activeElement === restoreFocus.input) canvas.focus({ preventScroll: true });
      restoreFocus = undefined;
    }, options);
  }
  let scrollbarGeometry = "";
  const previousOffset = [0, 0];
  const theme = matchMedia("(prefers-color-scheme: dark)");
  const maxRows = 5;
  const colors = new Map<string, string>();
  const colorProbe = document.createElement("span");
  colorProbe.hidden = true;
  editor.append(colorProbe);
  let hoverTimer = 0;
  let dismissTimer = 0;
  let pendingHover: Hit | undefined;
  let caretHighlights: CaretHighlights | undefined;
  let highlightSelection = "";
  let hovered: Hit | undefined;
  let hoverPointer: PointerEvent | undefined;
  let definitionControl = false;

  function updateScrollbars(width: number, height: number) {
    const range = [scroller.scrollWidth - width, scroller.scrollHeight - height];
    const offset = scrollOffsets.map(key => scroller[key]);
    const geometry = JSON.stringify([[width, height], range, offset]);
    if (geometry === scrollbarGeometry) return;
    const bars: [axis: number, start: number, length: number, thumbStart: number, thumbLength: number][] = JSON.parse(model.scrollbars(geometry));
    scrollbarGeometry = geometry;
    for (const [axis, { track, input, reveal }] of scrollbars.entries()) {
      const bar = bars.find(([direction]) => direction === axis);
      track.hidden = !bar;
      const scrolled = previousOffset[axis] !== offset[axis];
      previousOffset[axis] = offset[axis];
      if (!bar) { track.removeAttribute("data-revealed"); continue; }
      const [, start, length, thumbStart, thumbLength] = bar;
      track.style.setProperty("--track-start", `${start}px`);
      track.style.setProperty("--track-length", `${length}px`);
      track.style.setProperty("--thumb-start", `${thumbStart}px`);
      track.style.setProperty("--thumb-length", `${thumbLength}px`);
      input.max = String(range[axis]);
      if (scrolled) reveal(true);
      input.valueAsNumber = offset[axis];
    }
  }

  function cancelPendingHover() {
    clearTimeout(hoverTimer);
    hoverTimer = 0;
    pendingHover = undefined;
  }

  function dismissHover() {
    popup.hidden = true;
    popup.removeAttribute("aria-label");
    hovered = undefined;
  }

  function hideHover() {
    keepHover();
    dismissHover();
  }

  function leaveHover() {
    cancelPendingHover();
    if (hovered && !dismissTimer) {
      dismissTimer = window.setTimeout(() => {
        dismissTimer = 0;
        dismissHover();
      }, 180);
    }
  }

  function keepHover() {
    cancelPendingHover();
    clearTimeout(dismissTimer);
    dismissTimer = 0;
  }

  function showHover(hit: Hit) {
    hoverTimer = 0;
    const { row, visual } = hit;
    const content = visual === undefined ? null : model.hover(visual);
    keepHover();
    if (!content) {
      dismissHover();
      return;
    }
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
    const x = textWidth(displayed.slice(rows[row].start, visual));
    const y = inset + row * rowHeight - scroller.scrollTop;
    const top = -editor.getBoundingClientRect().top;
    showNear(popup, textInset + x - scroller.scrollLeft, y, rowHeight, top, top + innerHeight);
    if (hovered?.visual !== visual) popup.scrollTop = 0;
    hovered = hit;
  }

  function refreshHover() {
    draw();
    if (hovered && !dismissTimer && !pendingHover) showHover(hovered);
  }

  function showNear(popup: HTMLElement, x: number, y: number, line: number, top = 0, bottom = canvas.clientHeight) {
    const below = y + line + 4;
    popup.style.left = Math.max(0, Math.min(x, editor.clientWidth - popup.offsetWidth)) + "px";
    popup.style.top = (below + popup.offsetHeight <= bottom
      ? below
      : Math.max(top, y - popup.offsetHeight - 4)) + "px";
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
  let displayed = "";
  let layoutWidth = 0;
  let wordWrap = true;
  let layoutRevision: bigint | undefined;
  let rows: VisualRow[] = [];
  let diagnostics: Diagnostic[] = [];
  let caretHit: Hit | undefined;
  let gutterWidth = 0;
  let textInset = inset;

  function syncText(width: number) {
    const value = model.source;
    if (model.revision !== layoutRevision || width !== layoutWidth || wordWrap !== model.word_wrap) {
      hideHover();
      if (value !== source) canvas.textContent = value;
      source = value;
      caretHighlights = undefined;
      layoutWidth = width;
      layoutRevision = model.revision;
      wordWrap = model.word_wrap;
      caretHit = undefined;
      diagnostics = model.diagnostics();
      const gutter: GutterLine[] = lineNumbers || foldControls ? JSON.parse(model.gutter_lines()) : [];
      gutterWidth = (foldControls ? foldWidth : 0) + (lineNumbers ? inset + textWidth(String(gutter.at(-1)?.number ?? 1)) : 0);
      textInset = inset + gutterWidth;
      let offset = 0;
      displayed = "";
      const styles = model.highlights().map(([kind, text]) => {
        const start = offset;
        offset += text.length;
        displayed += text;
        return { kind, start, end: offset };
      });
      let start = 0;
      let style = 0;
      let logical = 0;
      let startsLine = true;
      rows = Array.from(model.visual_line_ends(Math.max(1, width - textInset - inset), textWidth), (end) => {
        const hardBreak = displayed[end] === "\n";
        const row: VisualRow = { start, end, hardBreak, runs: [], gutter: startsLine ? gutter[logical] : undefined };
        while (styles[style]?.end <= start) style++;
        for (let i = style; styles[i]?.start < end; i++) {
          const span = styles[i];
          row.runs.push([span.kind, displayed.slice(Math.max(start, span.start), Math.min(end, span.end))]);
        }
        start = end + Number(hardBreak);
        startsLine = hardBreak;
        logical += Number(hardBreak);
        return row;
      });
      const contentWidth = rows.reduce((max, { start, end }) =>
        Math.max(max, textWidth(displayed.slice(start, end))), 0);
      scroller.style.setProperty("--ebi-content-width", Math.ceil(textInset + inset + contentWidth) + "px");
      scroller.style.setProperty("--ebi-content-height", 2 * inset + rows.length * rowHeight + "px");
      editor.style.setProperty("--ebi-editor-height", editorHeight(rows.length) + "px");
    }
    if (!composing && source !== committedSource) {
      committedSource = source;
      onSourceChange(source);
    }
  }

  function syntaxColor(kind: string) {
    if (!colors.has(kind)) {
      if (kind === "inlay") {
        colors.set(kind, model.inlay_color(theme.matches));
      } else {
        colorProbe.className = kind ? "syntax-" + kind : "";
        colors.set(kind, getComputedStyle(colorProbe).color);
      }
    }
    return colors.get(kind)!;
  }

  function textWidth(text: string) {
    return context.measureText(text.replaceAll("\t", "    ")).width;
  }

  function position(offset: number, hint?: Hit) {
    const visual = model.display_offset(offset, false);
    let row = rows.findLastIndex(({ start }) => start <= visual);
    if (hint?.visual === visual && hint.row === row - 1 && rows[hint.row].end === visual) row--;
    return { row, x: textWidth(displayed.slice(rows[row].start, visual)) };
  }

  function offsetAt(row: number, x: number, glyph = false) {
    const index = Math.min(rows.length - 1, Math.max(0, row));
    const { start, end } = rows[index];
    let previous = 0;
    let visual = end;
    for (const { segment, index: offset } of graphemes.segment(displayed.slice(start, end))) {
      const next = previous + textWidth(segment);
      if (x < (glyph ? next : (previous + next) / 2)) {
        visual = start + offset;
        break;
      }
      previous = next;
    }
    return { row: index, offset: model.source_offset(visual), visual };
  }

  function draw(reveal = false, refreshFind = true) {
    const width = scroller.clientWidth;
    if (signal.aborted || !width) return;
    context.font = editorFont;
    syncText(width);
    if (refreshFind && !findBar.hidden) showFind();
    const height = scroller.clientHeight;
    if (!height) return;
    const ratio = devicePixelRatio;
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.font = editorFont;
    context.textBaseline = "middle";
    context.clearRect(0, 0, width, height);

    const [anchor, cursor] = model.selection();
    const first = Math.min(anchor, cursor);
    const last = Math.max(anchor, cursor);
    const caret = position(cursor, caretHit);
    if (reveal) {
      scroller.scrollLeft = Math.max(
        Math.min(scroller.scrollLeft, caret.x),
        caret.x + textInset + inset - width,
      );
      scroller.scrollTop = Math.max(
        Math.min(scroller.scrollTop, caret.row * rowHeight),
        (caret.row + 1) * rowHeight - height + 2 * inset,
      );
    }
    const top = scroller.scrollTop;
    const scrollLeft = scroller.scrollLeft;
    updateScrollbars(width, height);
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

    const firstRow = Math.max(0, Math.floor((top - inset) / rowHeight));
    const lastRow = Math.min(rows.length, Math.ceil((top + height - inset) / rowHeight));
    context.save();
    context.beginPath();
    context.rect(gutterWidth, 0, Math.max(0, width - gutterWidth), height);
    context.clip();
    for (const [index, { indent, body }] of caretHighlights.guides.entries()) {
      if (model.display_offset(body.end, false) <= rows[firstRow]?.start || model.display_offset(body.start, true) > rows[lastRow - 1]?.end) continue;
      const first = position(body.start).row;
      const last = position(body.end - 1).row;
      const x = textInset + textWidth(source.slice(indent.start, indent.end)) - scrollLeft;
      context.fillStyle = syntaxColor(index === caretHighlights.active_guide ? "active-guide" : "guide");
      context.fillRect(x, inset + first * rowHeight - top, 1, (last - first + 1) * rowHeight);
    }
    const visibleRange = ({ start, end }: TextRange) => ({
      start: model.display_offset(start, true), end: model.display_offset(end, false),
    });
    const selection = first === last ? undefined : visibleRange({ start: first, end: last });
    const marks = !findBar.hidden && firstRow < lastRow
      ? model.find_marks(model.source_offset(rows[firstRow].start), model.source_offset(rows[lastRow - 1].end))
      : [];
    const matches = [];
    for (let i = 0; i < marks.length; i += 3) {
      const range = visibleRange({start: marks[i], end: marks[i + 1]});
      if (range.start !== range.end || marks[i] === marks[i + 1]) {
        matches.push({ ...range, active: marks[i + 2] !== 0 });
      }
    }
    const selectedMatch = selection && matches.some(match => match.active && match.start === selection.start && match.end === selection.end);
    const highlights = [
      [caretHighlights.occurrences.map(visibleRange), false],
      [(caretHighlights.brackets ?? []).map(visibleRange), true],
    ] as const;
    const underlines: [number, number, Severity | "definition"][] = diagnostics
      .filter(([, , kind]) => kind !== "unused")
      .map(([start, end, kind]) => [model.display_offset(start, true), model.display_offset(end, false), kind]);
    let linked = false;
    if (definitionControl && hoverPointer && !hoverPointer.buttons && !inGutter(hoverPointer)) {
      const { row, x } = pointerPosition(hoverPointer);
      const visual = glyphAt(row, x)?.visual;
      const range = visual === undefined ? undefined : model.definition_link(visual);
      if (range) {
        linked = true;
        underlines.push([range[0], range[1], "definition"]);
      }
    }
    canvas.style.cursor = linked || (hoverPointer && foldAt(hoverPointer)) ? "pointer" : "";

    for (let i = firstRow; i < lastRow; i++) {
      const y = inset + i * rowHeight - top;
      const { start, end, hardBreak, runs } = rows[i];
      for (const [ranges, outline] of highlights) {
        context.fillStyle = syntaxColor("occurrence");
        context.strokeStyle = syntaxColor("bracket");
        context.lineWidth = 1;
        for (const range of ranges) {
          if (range.start >= end || range.end <= start) continue;
          const left = textWidth(displayed.slice(start, Math.max(start, range.start)));
          const right = textWidth(displayed.slice(start, Math.min(end, range.end)));
          const x = textInset + left - scrollLeft;
          if (outline) context.strokeRect(x + 0.5, y + 1.5, Math.max(1, right - left - 1), rowHeight - 3);
          else context.fillRect(x, y, right - left, rowHeight);
        }
      }
      if (selection && !selectedMatch &&
          selection.end > start && (selection.start < end || hardBreak && selection.start === end)) {
        const from = textWidth(displayed.slice(start, Math.max(selection.start, start)));
        const to = textWidth(displayed.slice(start, Math.min(selection.end, end)));
        context.fillStyle = syntaxColor("selection");
        context.fillRect(textInset + from - scrollLeft, y, Math.max(2, to - from), rowHeight);
      }
      for (const match of matches) {
        if (match.start === match.end
          ? match.start < start || match.start > end || (match.start === end && !hardBreak && i + 1 < rows.length)
          : match.start >= end || match.end <= start) continue;
        const from = textWidth(displayed.slice(start, Math.max(match.start, start)));
        const to = textWidth(displayed.slice(start, Math.min(match.end, end)));
        context.fillStyle = syntaxColor(match.active ? "active-find" : "find");
        context.fillRect(textInset + from - scrollLeft, y, Math.max(2, to - from), rowHeight);
      }
      let x = textInset - scrollLeft;
      for (const [kind, text] of runs) {
        const advance = textWidth(text);
        context.fillStyle = syntaxColor(kind);
        context.fillText(text.replaceAll("\t", "    "), x, y + rowHeight / 2);
        x += advance;
      }
      for (const [from, to, kind] of underlines) {
        if (from >= end && !(hardBreak && from === end) || to <= start) continue;
        const left = textWidth(displayed.slice(start, Math.max(start, from)));
        const right = textWidth(displayed.slice(start, Math.min(end, to)));
        context.fillStyle = syntaxColor(kind);
        context.fillRect(textInset + left - scrollLeft, y + rowHeight - 2, Math.max(minDiagnosticWidth, right - left), 1.5);
      }
    }

    const caretX = textInset + caret.x - scrollLeft;
    const caretY = inset + caret.row * rowHeight - top;
    if (focused) {
      context.fillStyle = syntaxColor("");
      context.fillRect(caretX, caretY + 3, 1.5, rowHeight - 6);
    }
    context.restore();
    if (gutterWidth) {
      context.save();
      context.textAlign = "right";
      context.fillStyle = context.strokeStyle = syntaxColor("");
      context.lineWidth = 1.25;
      for (let i = firstRow; i < lastRow; i++) {
        const gutter = rows[i].gutter;
        if (!gutter) continue;
        const y = inset + (i + 0.5) * rowHeight - top;
        if (lineNumbers) {
          context.globalAlpha = focused && i === caret.row ? 0.8 : 0.48;
          context.fillText(String(gutter.number), gutterWidth - (foldControls ? foldWidth : 0), y);
        }
        if (foldControls && gutter.folded !== null) {
          context.globalAlpha = 0.6;
          const x = gutterWidth - foldWidth / 2;
          context.beginPath();
          if (gutter.folded) {
            context.moveTo(x - 2, y - 3);
            context.lineTo(x + 1, y);
            context.lineTo(x - 2, y + 3);
          } else {
            context.moveTo(x - 3, y - 1.5);
            context.lineTo(x, y + 1.5);
            context.lineTo(x + 3, y - 1.5);
          }
          context.stroke();
        }
      }
      context.restore();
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
      return new DOMRect(bounds.x + textInset + x - scroller.scrollLeft, bounds.y + inset + row * rowHeight - scroller.scrollTop,
        textWidth(source.slice(offset, offset + 1)), rowHeight);
    });
    edit!.updateCharacterBounds(rangeStart, cells);
  }, options);

  canvas.addEventListener("focus", () => { model.focus(true); draw(); }, options);
  canvas.addEventListener("blur", () => { stopDragScroll(); model.focus(false); draw(); }, options);
  canvas.addEventListener("keydown", (event) => {
    if (event.key === "Control" || event.key === "Meta") return;
    hideHover();
    const control = controlPressed(event);
    const key = event.key;
    const format = control && !event.altKey && !event.shiftKey && key.toLowerCase() === "s";
    if (format) event.preventDefault();
    if (event.isComposing || composing) return;
    if (find({action: "key", key, ...modifiers(event)})) {
      event.preventDefault();
      return;
    }
    if (model.shortcut(JSON.stringify({ key, ...modifiers(event) }))) {
      event.preventDefault();
      draw(true);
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
    let vertical: number | undefined;
    if (action === "up" || action === "down") {
      const offset = model.selection()[1];
      const caret = position(offset, caretHit);
      const direction = action === "up" ? -1 : 1;
      let row = caret.row + direction;
      caretHit = offsetAt(row, caret.x);
      while (caretHit.offset === offset && row + direction >= 0 && row + direction < rows.length) {
        row += direction;
        caretHit = offsetAt(row, caret.x);
      }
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
  for (const type of ["keydown", "keyup"] as const) {
    window.addEventListener(type, event => {
      const control = controlPressed(event);
      if (control !== definitionControl) {
        definitionControl = control;
        if (hoverPointer) draw();
      }
    }, options);
  }
  window.addEventListener("blur", () => {
    definitionControl = false;
    hoverPointer = undefined;
    hideHover();
    draw();
  }, options);
  for (const action of ["copy", "cut", "paste"] as const) {
    document.addEventListener(action, (event) => {
      if (document.activeElement !== canvas) return;
      model.clipboard(event);
      draw(true);
    }, options);
  }

  function pointerPosition(event: PointerEvent, clampToViewport = false) {
    const bounds = canvas.getBoundingClientRect();
    const localX = event.clientX - bounds.x;
    const localY = event.clientY - bounds.y;
    return {
      row: Math.floor(((clampToViewport ? Math.max(0, Math.min(bounds.height, localY)) : localY) - inset + scroller.scrollTop) / rowHeight),
      x: (clampToViewport ? Math.min(bounds.width, Math.max(gutterWidth, localX)) : localX) - textInset + scroller.scrollLeft,
    };
  }
  function foldAt(event: PointerEvent) {
    if (!foldControls) return;
    const x = event.clientX - canvas.getBoundingClientRect().x;
    if (x < gutterWidth - foldWidth || x >= gutterWidth) return;
    const line = rows[pointerPosition(event).row]?.gutter;
    return line?.folded == null ? undefined : line;
  }

  function inGutter(event: PointerEvent) {
    return event.clientX - canvas.getBoundingClientRect().x < gutterWidth;
  }

  function toggleFold(event: PointerEvent) {
    const line = foldAt(event);
    if (!line || !model.toggle_fold_at_line(line.number)) return false;
    canvas.focus({ preventScroll: true });
    draw();
    return true;
  }
  function pointerHit(event: PointerEvent, clampToViewport = false) {
    const { row, x } = pointerPosition(event, clampToViewport);
    return offsetAt(row, x);
  }
  function glyphAt(row: number, x: number, allowLineEnd = false) {
    const line = rows[row];
    if (!line || x < 0) return;
    const padding = allowLineEnd && line.hardBreak ? minDiagnosticWidth : 0;
    if (x < textWidth(displayed.slice(line.start, line.end)) + padding) return offsetAt(row, x, true);
  }

  let dragPointer: PointerEvent | undefined;
  let dragFrame = 0;
  let dragTime = 0;
  const remainder = [0, 0];

  function stopDragScroll() {
    cancelAnimationFrame(dragFrame);
    dragFrame = 0;
    dragPointer = undefined;
    remainder.fill(0);
  }

  function dragBounds() {
    const bounds = canvas.getBoundingClientRect();
    return [Math.min(bounds.right, bounds.left + gutterWidth), bounds.top, bounds.right, bounds.bottom] as const;
  }

  function scrollSelection(now: number) {
    dragFrame = 0;
    if (!dragPointer || signal.aborted) return;
    if (now <= dragTime) {
      dragFrame = requestAnimationFrame(scrollSelection);
      return;
    }
    const point = new Float32Array([dragPointer.clientX, dragPointer.clientY]);
    const delta = model.selection_drag_delta(point, new Float32Array(dragBounds()), now - dragTime);
    dragTime = now;
    const available = [scroller.scrollWidth - scroller.clientWidth, scroller.scrollHeight - scroller.clientHeight];
    let moving = false;
    let changed = false;
    for (const [axis, key] of scrollOffsets.entries()) {
      const previous = scroller[key];
      const target = Math.max(0, Math.min(available[axis], previous + delta[axis] + remainder[axis]));
      if (target === previous) continue;
      scroller[key] = target;
      remainder[axis] = target - scroller[key];
      changed ||= previous !== scroller[key];
      moving = true;
    }
    if (changed) {
      const { row, x } = pointerPosition(dragPointer, true);
      const hit = offsetAt(row, x);
      if (!model.pointer_move(pointerInput(dragPointer, hit, undefined, true))) {
        stopDragScroll();
        return;
      }
      caretHit = hit;
      draw();
    }
    if (moving) dragFrame = requestAnimationFrame(scrollSelection);
  }
  function pointerInput(event: PointerEvent, hit?: Hit, glyphOffset?: number, autoscroll = false) {
    return JSON.stringify({
      id: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      touch: event.pointerType === "touch",
      time: event.timeStamp,
      ...modifiers(event),
      offset: hit?.offset,
      glyph_offset: glyphOffset,
      autoscroll,
    });
  }
  function revealPointer(hit: Hit) {
    canvas.focus({ preventScroll: true });
    caretHit = model.selection()[1] === hit.offset ? hit : undefined;
    draw(true);
  }
  canvas.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || !event.isPrimary) return;
    hideHover();
    event.preventDefault();
    if (event.pointerType !== "touch" && toggleFold(event)) return;
    const { row, x } = pointerPosition(event);
    const hit = offsetAt(row, x);
    const glyph = inGutter(event) ? undefined : glyphAt(row, x)?.visual;
    if (model.pointer_down(pointerInput(event, hit, glyph))) {
      canvas.setPointerCapture(event.pointerId);
      revealPointer(hit);
    }
  }, options);
  canvas.addEventListener("pointermove", (event) => {
    const wasLinking = definitionControl;
    definitionControl = controlPressed(event);
    hoverPointer = event.pointerType === "touch" ? undefined : event;
    const [left, top, right, bottom] = dragBounds();
    const outside = event.clientX < left || event.clientX > right || event.clientY < top || event.clientY > bottom;
    const { row, x } = pointerPosition(event, outside && canvas.hasPointerCapture(event.pointerId));
    const hit = offsetAt(row, x);
    if (model.pointer_move(pointerInput(event, hit))) {
      caretHit = hit;
      if (outside && canvas.hasPointerCapture(event.pointerId)) {
        dragPointer = event;
        if (!dragFrame) {
          dragTime = performance.now();
          dragFrame = requestAnimationFrame(scrollSelection);
        }
      } else stopDragScroll();
      draw(!outside);
      return;
    }
    const fold = foldAt(event);
    canvas.style.cursor = fold ? "pointer" : "";
    canvas.title = fold ? (fold.folded ? "Unfold" : "Fold") : "";
    if (wasLinking || definitionControl) draw();
    const glyph = event.pointerType === "touch" || inGutter(event) ? undefined : glyphAt(row, x, true);
    if (glyph && hovered?.visual === glyph.visual) {
      keepHover();
      return;
    }
    if (glyph && pendingHover?.visual === glyph.visual) return;
    leaveHover();
    if (glyph) {
      pendingHover = glyph;
      hoverTimer = window.setTimeout(() => showHover(glyph), 420);
    }
  }, options);
  canvas.addEventListener("pointerup", (event) => {
    stopDragScroll();
    const mouse = event.pointerType !== "touch";
    const hit = pointerHit(event, mouse);
    const input = pointerInput(event, hit);
    if (!mouse && model.pointer_is_tap(input) && toggleFold(event)) {
      model.pointer_cancel(input);
      return;
    }
    if (mouse && model.pointer_move(input)) caretHit = hit;
    if (model.pointer_up(input)) revealPointer(hit);
    else if (mouse) draw();
  }, options);
  for (const type of ["pointercancel", "lostpointercapture"] as const) {
    canvas.addEventListener(type, (event) => {
      stopDragScroll();
      model.pointer_cancel(pointerInput(event));
    }, options);
  }
  canvas.addEventListener("contextmenu", (event) => {
    if (!(event instanceof PointerEvent) || event.pointerType !== "touch") return;
    event.preventDefault();
    const hit = pointerHit(event);
    if (model.pointer_long_press(pointerInput(event, hit))) revealPointer(hit);
  }, options);
  canvas.addEventListener("pointerleave", () => {
    hoverPointer = undefined;
    leaveHover();
    if (definitionControl) draw();
  }, options);
  popup.addEventListener("pointerenter", keepHover, options);
  popup.addEventListener("pointerleave", leaveHover, options);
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

  const observer = new ResizeObserver(() => {
    hideHover();
    draw(document.activeElement === canvas);
  });
  observer.observe(scroller);
  theme.addEventListener("change", () => {
    colors.clear();
    refreshHover();
  }, options);
  signal.addEventListener("abort", () => { stopDragScroll(); hideHover(); observer.disconnect(); colorProbe.remove(); }, { once: true });
  draw();
  return (error?: { range: [number, number]; message: string }) => {
    model.set_preview_error(JSON.stringify(error ? [{ start: error.range[0], end: error.range[1] }, error.message] : null));
    diagnostics = model.diagnostics();
    refreshHover();
  };
}
