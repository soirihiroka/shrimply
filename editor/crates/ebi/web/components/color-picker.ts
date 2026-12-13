import { clamp, el } from "../dom";

export type Rgba = { r: number; g: number; b: number; a: number };
type Hsva = { h: number; s: number; v: number; a: number };

const RECENT_KEY = "shrimply-ebi-recent-colors";
const RECENT_LIMIT = 8;
const THUMB_RADIUS = 10;

// Adwaita 45-color palette (9 columns x 5 shades), matching components-core/src/color.rs.
const PALETTE: readonly (readonly [string, string])[] = [
  ["Very Light Blue", "#99c1f1"], ["Light Blue", "#62a0ea"], ["Blue", "#3584e4"], ["Dark Blue", "#1c71d8"], ["Very Dark Blue", "#1a5fb4"],
  ["Very Light Green", "#8ff0a4"], ["Light Green", "#57e389"], ["Green", "#33d17a"], ["Dark Green", "#2ec27e"], ["Very Dark Green", "#26a269"],
  ["Very Light Yellow", "#f9f06b"], ["Light Yellow", "#f8e45c"], ["Yellow", "#f6d32d"], ["Dark Yellow", "#f5c211"], ["Very Dark Yellow", "#e5a50a"],
  ["Very Light Orange", "#ffbe6f"], ["Light Orange", "#ffa348"], ["Orange", "#ff7800"], ["Dark Orange", "#e66100"], ["Very Dark Orange", "#c64600"],
  ["Very Light Red", "#f66151"], ["Light Red", "#ed333b"], ["Red", "#e01b24"], ["Dark Red", "#c01c28"], ["Very Dark Red", "#a51d2d"],
  ["Very Light Purple", "#dc8add"], ["Light Purple", "#c061cb"], ["Purple", "#9141ac"], ["Dark Purple", "#813d9c"], ["Very Dark Purple", "#613583"],
  ["Very Light Brown", "#cdab8f"], ["Light Brown", "#b5835a"], ["Brown", "#986a44"], ["Dark Brown", "#865e3c"], ["Very Dark Brown", "#63452c"],
  ["White", "#ffffff"], ["Light Gray 1", "#f6f5f4"], ["Light Gray 2", "#deddda"], ["Light Gray 3", "#c0bfbc"], ["Light Gray 4", "#9a9996"],
  ["Dark Gray 1", "#77767b"], ["Dark Gray 2", "#5e5c64"], ["Dark Gray 3", "#3d3846"], ["Dark Gray 4", "#241f31"], ["Black", "#000000"],
];

const CHECK_ICON =
  '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M13.2 4.3 6.5 11 2.8 7.3" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>';
const CLOSE_ICON =
  '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8m0-8-8 8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>';
const PICKER_ICON =
  '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="m11.8 2.2 2 2-1.7 1.7.7.7-1 1-.7-.7-4.8 4.8L3.5 13l-1-.5.5-2.8L7.8 4.9l-.7-.7 1-1 .7.7z" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/></svg>';

function byteHex(value: number) {
  return clamp(Math.round(value), 0, 255).toString(16).padStart(2, "0");
}

export function formatHex(color: Rgba, withAlpha: boolean): string {
  const base = `#${byteHex(color.r)}${byteHex(color.g)}${byteHex(color.b)}`;
  return withAlpha && color.a < 255 ? `${base}${byteHex(color.a)}` : base;
}

function formatHexDisplay(color: Rgba, withAlpha: boolean): string {
  const base = `#${byteHex(color.r)}${byteHex(color.g)}${byteHex(color.b)}`;
  return (withAlpha ? `${base}${byteHex(color.a)}` : base).toUpperCase();
}

export function parseHexColor(text: string, withAlpha = true): Rgba | null {
  const raw = text.trim().replace(/^#/, "");
  if (!/^[\da-f]+$/i.test(raw)) return null;
  let r: number;
  let g: number;
  let b: number;
  let a = 255;
  if (raw.length === 3 || raw.length === 4) {
    r = parseInt(raw[0] + raw[0], 16);
    g = parseInt(raw[1] + raw[1], 16);
    b = parseInt(raw[2] + raw[2], 16);
    if (raw.length === 4) a = parseInt(raw[3] + raw[3], 16);
  } else if (raw.length === 6 || raw.length === 8) {
    r = parseInt(raw.slice(0, 2), 16);
    g = parseInt(raw.slice(2, 4), 16);
    b = parseInt(raw.slice(4, 6), 16);
    if (raw.length === 8) a = parseInt(raw.slice(6, 8), 16);
  } else {
    return null;
  }
  return { r, g, b, a: withAlpha ? a : 255 };
}

function rgbaEqual(left: Rgba, right: Rgba) {
  return left.r === right.r && left.g === right.g && left.b === right.b && left.a === right.a;
}

function rgbaToCss({ r, g, b, a }: Rgba) {
  return a < 255 ? `rgb(${r} ${g} ${b} / ${(a / 255).toFixed(4)})` : `rgb(${r} ${g} ${b})`;
}

function isLight({ r, g, b }: Rgba) {
  return r * 0.3 + g * 0.59 + b * 0.11 > 127.5;
}

function rgbaToHsva({ r, g, b, a }: Rgba): Hsva {
  const rf = r / 255;
  const gf = g / 255;
  const bf = b / 255;
  const max = Math.max(rf, gf, bf);
  const min = Math.min(rf, gf, bf);
  const delta = max - min;
  let h = 0;
  if (delta > 0) {
    if (max === rf) h = 60 * (((gf - bf) / delta) % 6);
    else if (max === gf) h = 60 * ((bf - rf) / delta + 2);
    else h = 60 * ((rf - gf) / delta + 4);
    if (h < 0) h += 360;
  }
  const s = max === 0 ? 0 : delta / max;
  return { h, s, v: max, a: a / 255 };
}

function hsvaToRgba({ h, s, v, a }: Hsva): Rgba {
  const hue = ((h % 360) + 360) % 360;
  const c = v * s;
  const x = c * (1 - Math.abs(((hue / 60) % 2) - 1));
  const m = v - c;
  let rf = 0;
  let gf = 0;
  let bf = 0;
  if (hue < 60) [rf, gf, bf] = [c, x, 0];
  else if (hue < 120) [rf, gf, bf] = [x, c, 0];
  else if (hue < 180) [rf, gf, bf] = [0, c, x];
  else if (hue < 240) [rf, gf, bf] = [0, x, c];
  else if (hue < 300) [rf, gf, bf] = [x, 0, c];
  else [rf, gf, bf] = [c, 0, x];
  return {
    r: Math.round((rf + m) * 255),
    g: Math.round((gf + m) * 255),
    b: Math.round((bf + m) * 255),
    a: Math.round(clamp(a, 0, 1) * 255),
  };
}

function updateHsvaColor(current: Hsva, next: Rgba): Hsva {
  const converted = rgbaToHsva(next);
  if (converted.s <= 1e-6 || converted.v <= 1e-6) converted.h = current.h;
  return converted;
}

function loadRecent(): Rgba[] {
  try {
    const stored = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]");
    if (!Array.isArray(stored)) return [];
    return stored
      .map((item) => (typeof item === "string" ? parseHexColor(item, true) : null))
      .filter((color): color is Rgba => color !== null)
      .slice(0, RECENT_LIMIT);
  } catch {
    return [];
  }
}

function rememberRecent(color: Rgba) {
  const next = [color, ...loadRecent().filter((item) => !rgbaEqual(item, color))].slice(0, RECENT_LIMIT);
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(next.map((item) => formatHexDisplay(item, true))));
  } catch {
    // Ignore storage quota or private-mode restrictions.
  }
}

type SwatchShape = "rounded" | "top" | "middle" | "bottom";

function makeSwatch(color: Rgba, shape: SwatchShape, title: string, onSelect: () => void) {
  const fill = el("span", "ebi-color-swatch-fill");
  fill.style.background = rgbaToCss(color);
  const button = el(
    "button",
    "ebi-color-swatch",
    {
      type: "button",
      title,
      "aria-label": title,
      role: "radio",
      "aria-checked": "false",
    },
    fill,
    el("span", "ebi-color-swatch-check", { html: CHECK_ICON }),
  );
  button.dataset.shape = shape;
  button.dataset.tone = isLight(color) ? "light" : "dark";
  button.addEventListener("click", onSelect);
  return {
    element: button,
    color,
    setSelected(selected: boolean) {
      button.setAttribute("aria-checked", String(selected));
      button.classList.toggle("selected", selected);
    },
  };
}

function bindSliderDrag(
  element: HTMLElement,
  signal: AbortSignal,
  onPosition: (x: number, y: number, rect: DOMRect) => void,
) {
  element.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    element.focus({ preventScroll: true });
    element.setPointerCapture(event.pointerId);
    const apply = (ev: PointerEvent) => {
      const rect = element.getBoundingClientRect();
      onPosition(ev.clientX - rect.left, ev.clientY - rect.top, rect);
    };
    apply(event);
    const onMove = (ev: PointerEvent) => {
      if (ev.pointerId === event.pointerId) apply(ev);
    };
    const stop = (ev: PointerEvent) => {
      if (ev.pointerId !== event.pointerId) return;
      element.removeEventListener("pointermove", onMove);
      element.removeEventListener("pointerup", stop);
      element.removeEventListener("pointercancel", stop);
    };
    element.addEventListener("pointermove", onMove, { signal });
    element.addEventListener("pointerup", stop, { signal });
    element.addEventListener("pointercancel", stop, { signal });
  }, { signal });
}

export type ColorPickerControl = {
  element: HTMLElement;
  focusTarget: HTMLElement;
  setColor(hex: string | null): void;
  setLabel(label: string): void;
};

type EyeDropperCtor = new () => { open(): Promise<{ sRGBHex: string }> };

export function createColorPicker(options: {
  id: string;
  label: string;
  initial: string | null;
  withAlpha?: boolean;
  signal: AbortSignal;
  onChange: (hex: string) => void;
}): ColorPickerControl {
  const withAlpha = options.withAlpha ?? true;
  let current: Rgba = parseHexColor(options.initial ?? "#3584e4", withAlpha) ?? { r: 53, g: 132, b: 228, a: 255 };
  let label = options.label;
  let activeDialog: HTMLDialogElement | undefined;

  const sampleFill = el("span", "ebi-color-sample-fill");
  const hexLabel = el("span", "ebi-color-hex");
  const button = el(
    "button",
    "ebi-color-button",
    { type: "button", id: options.id },
    el("span", "ebi-color-sample", undefined, sampleFill),
    hexLabel,
  );

  function syncButton() {
    sampleFill.style.background = rgbaToCss(current);
    hexLabel.textContent = formatHexDisplay(current, withAlpha && current.a < 255);
    button.setAttribute("aria-label", `Choose ${label.toLowerCase()}: ${hexLabel.textContent}`);
    button.title = `Select ${label.toLowerCase()}`;
  }
  syncButton();

  function openDialog() {
    activeDialog?.close();
    const dialogAbort = new AbortController();
    const onParentAbort = () => dialog.close();
    options.signal.addEventListener("abort", onParentAbort, { once: true });

    let draft = rgbaToHsva(current);
    const swatches: ReturnType<typeof makeSwatch>[] = [];

    const dialog = el("dialog", "ebi-color-dialog", { "aria-label": `Select ${label}` });
    activeDialog = dialog;

    // Header bar
    const header = el("header", "ebi-color-dialog-header");
    const EyeDropperApi = (window as Window & { EyeDropper?: EyeDropperCtor }).EyeDropper;
    if (EyeDropperApi) {
      const eyeDropper = el("button", "ebi-color-icon-button", {
        type: "button",
        title: "Pick a color from the screen",
        "aria-label": "Pick a color from the screen",
        html: PICKER_ICON,
      });
      eyeDropper.addEventListener("click", async () => {
        eyeDropper.disabled = true;
        try {
          const { sRGBHex } = await new EyeDropperApi().open();
          const parsed = parseHexColor(sRGBHex, withAlpha);
          if (parsed) setDraft(updateHsvaColor(draft, parsed));
        } catch {
          // User cancelled eyedropper.
        } finally {
          eyeDropper.disabled = false;
        }
      }, { signal: dialogAbort.signal });
      header.append(eyeDropper);
    } else {
      header.append(el("span", "ebi-color-header-spacer"));
    }

    const closeButton = el("button", "ebi-color-icon-button", {
      type: "button",
      title: "Cancel",
      "aria-label": "Cancel",
      html: CLOSE_ICON,
    });
    closeButton.addEventListener("click", () => dialog.close(), { signal: dialogAbort.signal });
    header.append(el("h4", undefined, { text: label || "Select color" }), closeButton);

    // Left selection column: preview + hex entry, vertical hue bar, SV plane, horizontal alpha bar
    const previewFill = el("span", "ebi-color-preview-fill");
    const hexInput = el("input", "ebi-color-hex-input", {
      type: "text",
      spellcheck: false,
      autocomplete: "off",
      maxLength: 9,
      "aria-label": "Hexadecimal color",
    });
    const valueRow = el("div", "ebi-color-value-row", undefined, el("span", "ebi-color-preview", undefined, previewFill), hexInput);

    const hueThumb = el("div", "ebi-color-thumb");
    const hueBar = el(
      "div",
      "ebi-color-hue",
      { tabIndex: 0, role: "slider", "aria-label": "Hue", "aria-valuemin": "0", "aria-valuemax": "360" },
      el("div", "ebi-color-hue-track"),
      hueThumb,
    );

    const planeTone = el("div", "ebi-color-plane-tone");
    const crosshairX = el("div", "ebi-color-crosshair-x");
    const crosshairY = el("div", "ebi-color-crosshair-y");
    const plane = el(
      "div",
      "ebi-color-plane",
      { tabIndex: 0, role: "application", "aria-label": "Saturation and value" },
      planeTone,
      el("div", "ebi-color-plane-shade"),
      crosshairX,
      crosshairY,
    );

    const alphaGradient = el("div", "ebi-color-alpha-gradient");
    const alphaThumb = el("div", "ebi-color-thumb");
    const alphaBar = el(
      "div",
      "ebi-color-alpha",
      { tabIndex: 0, role: "slider", "aria-label": "Alpha", "aria-valuemin": "0", "aria-valuemax": "100" },
      el("div", "ebi-color-alpha-track", undefined, alphaGradient),
      alphaThumb,
    );

    const selection = el("div", "ebi-color-selection", undefined, valueRow, hueBar, plane);
    if (withAlpha) selection.append(alphaBar);

    // Right palette column: 9x5 Adwaita palette, recent row, confirm button
    const paletteColumn = el("div", "ebi-color-palette-column");
    const paletteGrid = el("div", "ebi-color-palette", { role: "radiogroup", "aria-label": "Palette" });
    for (let col = 0; col < PALETTE.length; col += 5) {
      const column = el("div", "ebi-color-palette-col");
      for (let row = 0; row < 5; row++) {
        const [name, hex] = PALETTE[col + row];
        const color = parseHexColor(hex, false)!;
        const shape: SwatchShape = row === 0 ? "top" : row === 4 ? "bottom" : "middle";
        const swatch = makeSwatch(color, shape, `${name} (${hex.toUpperCase()})`, () => {
          setDraft(updateHsvaColor(draft, { ...color, a: withAlpha ? Math.round(draft.a * 255) : 255 }));
        });
        swatches.push(swatch);
        column.append(swatch.element);
      }
      paletteGrid.append(column);
    }
    paletteColumn.append(paletteGrid);

    const recentColors = loadRecent();
    if (recentColors.length > 0) {
      const recentRow = el("div", "ebi-color-recent-row", { role: "radiogroup", "aria-label": "Recent colors" });
      for (const recentColor of recentColors) {
        const swatch = makeSwatch(recentColor, "rounded", formatHexDisplay(recentColor, withAlpha), () => {
          setDraft(updateHsvaColor(draft, withAlpha ? recentColor : { ...recentColor, a: 255 }));
        });
        swatches.push(swatch);
        recentRow.append(swatch.element);
      }
      paletteColumn.append(el("div", "ebi-color-recent", undefined, el("span", undefined, { text: "Recent" }), recentRow));
    }

    const confirm = el("button", "ebi-color-confirm", {
      type: "button",
      title: "Confirm color",
      "aria-label": "Confirm color",
      html: CHECK_ICON,
    });
    paletteColumn.append(el("div", "ebi-color-actions", undefined, confirm));
    dialog.append(header, el("div", "ebi-color-dialog-body", undefined, selection, el("div", "ebi-color-divider"), paletteColumn));

    function renderDraft(syncHex = true) {
      const rgba = hsvaToRgba(draft);
      const hueCss = `hsl(${draft.h.toFixed(2)}deg 100% 50%)`;
      planeTone.style.background = `linear-gradient(to bottom, ${hueCss}, #fff)`;
      crosshairX.style.top = `${(1 - draft.s) * 100}%`;
      crosshairY.style.left = `${draft.v * 100}%`;
      const huePos = clamp(draft.h / 360, 0, 1);
      hueThumb.style.top = `calc(${THUMB_RADIUS}px + (100% - ${THUMB_RADIUS * 2}px) * ${huePos})`;
      hueBar.setAttribute("aria-valuenow", String(Math.round(draft.h)));
      alphaGradient.style.background = `linear-gradient(to right, rgb(${rgba.r} ${rgba.g} ${rgba.b} / 0), rgb(${rgba.r} ${rgba.g} ${rgba.b}))`;
      alphaThumb.style.left = `calc(${THUMB_RADIUS}px + (100% - ${THUMB_RADIUS * 2}px) * ${draft.a})`;
      alphaBar.setAttribute("aria-valuenow", String(Math.round(draft.a * 100)));
      previewFill.style.background = rgbaToCss(rgba);
      if (syncHex) {
        hexInput.value = formatHexDisplay(rgba, withAlpha);
        hexInput.classList.remove("error");
      }
      for (const swatch of swatches) swatch.setSelected(rgbaEqual(swatch.color, rgba));
    }

    function setDraft(next: Hsva, syncHex = true) {
      draft = {
        h: clamp(next.h, 0, 360),
        s: clamp(next.s, 0, 1),
        v: clamp(next.v, 0, 1),
        a: withAlpha ? clamp(next.a, 0, 1) : 1,
      };
      renderDraft(syncHex);
    }

    function commitDraft() {
      const rgba = hsvaToRgba(draft);
      rememberRecent(rgba);
      if (!rgbaEqual(current, rgba)) {
        current = rgba;
        syncButton();
        options.onChange(formatHex(rgba, withAlpha));
      }
      dialog.close();
    }

    confirm.addEventListener("click", commitDraft, { signal: dialogAbort.signal });

    // Hex text input
    const applyHexText = () => {
      const parsed = parseHexColor(hexInput.value, withAlpha);
      if (parsed) {
        setDraft(updateHsvaColor(draft, parsed), true);
      } else {
        hexInput.classList.add("error");
      }
    };
    hexInput.addEventListener("input", () => {
      hexInput.classList.remove("error");
      const parsed = parseHexColor(hexInput.value, withAlpha);
      if (parsed) setDraft(updateHsvaColor(draft, parsed), false);
    }, { signal: dialogAbort.signal });
    hexInput.addEventListener("blur", applyHexText, { signal: dialogAbort.signal });
    hexInput.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        applyHexText();
      }
    }, { signal: dialogAbort.signal });

    // Pointer drags on plane, hue, alpha
    bindSliderDrag(plane, dialogAbort.signal, (x, y, rect) => {
      const v = clamp(x / Math.max(rect.width, 1), 0, 1);
      const s = 1 - clamp(y / Math.max(rect.height, 1), 0, 1);
      setDraft({ ...draft, s, v });
    });
    bindSliderDrag(hueBar, dialogAbort.signal, (_x, y, rect) => {
      const span = Math.max(rect.height - THUMB_RADIUS * 2, 1);
      const h = clamp((y - THUMB_RADIUS) / span, 0, 1) * 360;
      setDraft({ ...draft, h });
    });
    bindSliderDrag(alphaBar, dialogAbort.signal, (x, _y, rect) => {
      const span = Math.max(rect.width - THUMB_RADIUS * 2, 1);
      const a = clamp((x - THUMB_RADIUS) / span, 0, 1);
      setDraft({ ...draft, a });
    });

    // Keyboard nudging matching components-core/src/math.rs color_selection_key
    const byteStep = 1 / 255;
    plane.addEventListener("keydown", (event) => {
      if (event.key === "ArrowLeft") setDraft({ ...draft, v: draft.v - byteStep });
      else if (event.key === "ArrowRight") setDraft({ ...draft, v: draft.v + byteStep });
      else if (event.key === "ArrowUp") setDraft({ ...draft, s: draft.s + byteStep });
      else if (event.key === "ArrowDown") setDraft({ ...draft, s: draft.s - byteStep });
      else return;
      event.preventDefault();
    }, { signal: dialogAbort.signal });
    hueBar.addEventListener("keydown", (event) => {
      if (event.key === "ArrowUp" || event.key === "ArrowLeft") setDraft({ ...draft, h: draft.h - 1 });
      else if (event.key === "ArrowDown" || event.key === "ArrowRight") setDraft({ ...draft, h: draft.h + 1 });
      else return;
      event.preventDefault();
    }, { signal: dialogAbort.signal });
    alphaBar.addEventListener("keydown", (event) => {
      if (event.key === "ArrowLeft" || event.key === "ArrowDown") setDraft({ ...draft, a: draft.a - byteStep });
      else if (event.key === "ArrowRight" || event.key === "ArrowUp") setDraft({ ...draft, a: draft.a + byteStep });
      else return;
      event.preventDefault();
    }, { signal: dialogAbort.signal });

    // Close on backdrop click
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) dialog.close();
    }, { signal: dialogAbort.signal });

    dialog.addEventListener("close", () => {
      dialogAbort.abort();
      options.signal.removeEventListener("abort", onParentAbort);
      if (activeDialog === dialog) activeDialog = undefined;
      dialog.remove();
    }, { once: true });

    renderDraft(true);
    document.body.append(dialog);
    dialog.showModal();
  }

  button.addEventListener("click", openDialog, { signal: options.signal });

  return {
    element: button,
    focusTarget: button,
    setColor(hex: string | null) {
      const parsed = hex ? parseHexColor(hex, withAlpha) : null;
      if (!parsed || rgbaEqual(parsed, current)) return;
      current = parsed;
      syncButton();
    },
    setLabel(nextLabel: string) {
      label = nextLabel;
      syncButton();
    },
  };
}
