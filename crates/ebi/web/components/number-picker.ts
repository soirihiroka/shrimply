const DEFAULT_DRAG_PIXELS = 3;
const DRAG_THRESHOLD_PIXELS = 2;
const MAX_DRAG_STEPS = 1_000_000;
const DEFAULT_MINIMUM = -1_000_000;
const DEFAULT_MAXIMUM = 1_000_000;

export type NumberPickerConfig = {
  min: number;
  max: number;
  step: number;
  suffix: string;
  ranged: boolean;
  digits: number;
};

export type NumberPickerControl = {
  element: HTMLElement;
  focusTarget: HTMLElement;
  configure(config: Partial<NumberPickerConfig> & { title?: string }): void;
  setValue(text: string): void;
  isEditing(): boolean;
};

function clamp(value: number, min: number, max: number) {
  return min <= max ? Math.min(max, Math.max(min, value)) : Math.min(min, Math.max(max, value));
}

export function decimalText(text: string) {
  text = text.replace(/^(-?)\./, (_, sign) => sign + "0.");
  const [mantissa, exponent] = text.toLowerCase().split("e");
  if (exponent === undefined || Math.abs(Number(exponent)) > 20) return text;
  const negative = mantissa.startsWith("-");
  const [whole, fraction = ""] = (negative ? mantissa.slice(1) : mantissa).split(".");
  const digits = whole + fraction;
  const point = whole.length + Number(exponent);
  const magnitude = point <= 0 ? "0." + "0".repeat(-point) + digits :
    point >= digits.length ? digits.padEnd(point, "0") : digits.slice(0, point) + "." + digits.slice(point);
  return (negative ? "-" : "") + magnitude;
}

export function digitsForStep(step: number): number {
  if (!Number.isFinite(step) || step <= 0) return 2;
  const normalized = decimalText(String(step));
  const dot = normalized.indexOf(".");
  if (dot < 0) return 0;
  return normalized.slice(dot + 1).replace(/0+$/, "").length;
}

function parseNumericWithSuffix(text: string): { value: number; suffix: string } | null {
  const match = text.trim().match(/^([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)\s*([a-zA-Z%]*)$/);
  if (!match) return null;
  const value = Number(match[1]);
  if (!Number.isFinite(value)) return null;
  return { value, suffix: match[2] };
}

function formatNumber(value: number, digits: number, fixed: boolean): string {
  const epsilon = Math.pow(10, -digits) / 2;
  const clean = Math.abs(value) < epsilon ? 0 : value;
  const rounded = clean.toFixed(digits);
  if (fixed || digits === 0) return rounded;
  return rounded.replace(/\.?0+$/, "") || "0";
}

function roundToDigits(value: number, digits: number): number {
  const scale = Math.pow(10, digits);
  return Math.round(value * scale) / scale;
}

export function createNumberPicker(options: {
  id: string;
  label: string;
  title?: string;
  config: NumberPickerConfig;
  initial: string;
  signal: AbortSignal;
  onChange: (value: string) => void;
  onCommit?: (value: string) => void;
}): NumberPickerControl {
  const config: NumberPickerConfig = { ...options.config };
  let numericValue: number | null = null;
  let rawText = options.initial;
  let editing = false;
  let editStartRaw = options.initial;
  let editStartNumeric: number | null = null;
  let lastPreviewSent: string | undefined;

  const root = document.createElement("div");
  root.className = "ebi-number-picker";

  // Display mode (GTK Button with ew-resize cursor, right-aligned numeric value + dim suffix)
  const display = document.createElement("button");
  display.type = "button";
  display.id = options.id;
  display.className = "ebi-number-display";
  display.title = "Click to type, drag horizontally to adjust";
  display.setAttribute("role", "spinbutton");
  display.setAttribute("aria-label", options.label);

  const valueSpan = document.createElement("span");
  valueSpan.className = "ebi-number-value";
  const suffixSpan = document.createElement("span");
  suffixSpan.className = "ebi-number-suffix";
  display.append(valueSpan, suffixSpan);

  // Entry mode (GTK Entry, shown on click-without-drag)
  const entry = document.createElement("input");
  entry.type = "text";
  entry.inputMode = "decimal";
  entry.className = "ebi-number-entry";
  entry.spellcheck = false;
  entry.autocomplete = "off";
  entry.hidden = true;
  entry.setAttribute("aria-label", options.label);
  if (options.title) entry.title = options.title;

  root.append(display, entry);

  function acceptNumeric(value: number): number {
    const clamped = clamp(Number.isFinite(value) ? value : 0, config.min, config.max);
    return clamp(roundToDigits(clamped, config.digits), config.min, config.max);
  }

  function encodedValue(value: number): string {
    const numText = formatNumber(value, config.digits, false);
    return config.suffix ? numText + config.suffix : numText;
  }

  function syncDisplay() {
    if (numericValue !== null) {
      const formatted = formatNumber(numericValue, config.digits, config.ranged && config.digits > 0);
      valueSpan.textContent = formatted;
      suffixSpan.textContent = config.suffix;
      suffixSpan.hidden = !config.suffix;
      display.setAttribute("aria-valuenow", String(numericValue));
      display.setAttribute("aria-valuemin", String(config.min));
      display.setAttribute("aria-valuemax", String(config.max));
      display.setAttribute("aria-valuetext", config.suffix ? `${formatted}${config.suffix}` : formatted);
    } else {
      valueSpan.textContent = rawText;
      suffixSpan.textContent = "";
      suffixSpan.hidden = true;
      display.removeAttribute("aria-valuenow");
      display.setAttribute("aria-valuetext", rawText);
    }
  }

  function applyExternalValue(text: string) {
    rawText = text;
    const parsed = parseNumericWithSuffix(text);
    if (parsed && (config.ranged || !parsed.suffix || parsed.suffix === config.suffix || !config.suffix)) {
      if (!config.ranged && parsed.suffix) config.suffix = parsed.suffix;
      if (!config.ranged) {
        const dot = text.trim().match(/\.(\d+)/);
        if (dot) config.digits = Math.max(config.digits, Math.min(dot[1].length, 4));
      }
      numericValue = config.ranged ? acceptNumeric(parsed.value) : parsed.value;
    } else {
      numericValue = null;
    }
    syncDisplay();
  }

  function beginEdit() {
    if (editing) return;
    editing = true;
    editStartRaw = rawText;
    editStartNumeric = numericValue;
    lastPreviewSent = undefined;
    entry.value = numericValue !== null
      ? (config.ranged ? formatNumber(numericValue, config.digits, false) : encodedValue(numericValue))
      : rawText;
    display.hidden = true;
    entry.hidden = false;
    entry.focus({ preventScroll: true });
    entry.select();
  }

  function finishEdit(commit: boolean) {
    if (!editing) return;
    editing = false;
    entry.hidden = true;
    display.hidden = false;

    if (!commit) {
      rawText = editStartRaw;
      numericValue = editStartNumeric;
      syncDisplay();
      if (lastPreviewSent !== undefined) {
        const restored = numericValue !== null ? encodedValue(numericValue) : rawText;
        if (restored !== lastPreviewSent) options.onChange(restored);
      }
      return;
    }

    const text = entry.value.trim();
    if (!text) {
      rawText = editStartRaw;
      numericValue = editStartNumeric;
      syncDisplay();
      return;
    }

    const parsed = parseNumericWithSuffix(text);
    if (parsed && (config.ranged || !parsed.suffix || parsed.suffix === config.suffix || !config.suffix)) {
      if (!config.ranged && parsed.suffix) config.suffix = parsed.suffix;
      if (!config.ranged) {
        const dot = text.match(/\.(\d+)/);
        config.digits = dot ? Math.min(dot[1].length, 4) : 0;
      }
      const next = acceptNumeric(parsed.value);
      numericValue = next;
      rawText = encodedValue(next);
      syncDisplay();
      options.onChange(rawText);
      options.onCommit?.(rawText);
    } else if (!config.ranged) {
      numericValue = null;
      rawText = text;
      syncDisplay();
      options.onChange(rawText);
      options.onCommit?.(rawText);
    } else {
      rawText = editStartRaw;
      numericValue = editStartNumeric;
      syncDisplay();
    }
  }

  // Entry mode events
  entry.addEventListener("input", () => {
    if (!editing) return;
    const text = entry.value.trim();
    const parsed = parseNumericWithSuffix(text);
    if (!parsed) return;
    if (config.ranged) {
      const next = acceptNumeric(parsed.value);
      const out = encodedValue(next);
      if (out !== lastPreviewSent) {
        lastPreviewSent = out;
        numericValue = next;
        rawText = out;
        options.onChange(out);
      }
    } else if (!parsed.suffix || parsed.suffix === config.suffix || !config.suffix) {
      const suffix = parsed.suffix || config.suffix;
      const out = decimalText(String(parsed.value)) + suffix;
      if (out !== lastPreviewSent) {
        lastPreviewSent = out;
        options.onChange(out);
      }
    }
  }, { signal: options.signal });

  entry.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      finishEdit(true);
      display.focus({ preventScroll: true });
    } else if (event.key === "Escape") {
      event.preventDefault();
      finishEdit(false);
      display.focus({ preventScroll: true });
    }
  }, { signal: options.signal });

  entry.addEventListener("blur", () => finishEdit(true), { signal: options.signal });

  // Drag scrub + Pointer Lock on Display button (modeled after GTK number_picker.rs)
  let dragging = false;
  let dragPointerId = -1;
  let dragStartValue = 0;
  let dragStartX = 0;
  let lastClientX = 0;
  let accumulatedX = 0;
  let moved = false;
  let pointerLockAttempted = false;
  let pointerLockPending = false;

  function applyDrag() {
    const rawSteps = Math.round(accumulatedX / DEFAULT_DRAG_PIXELS);
    const steps = clamp(rawSteps, -MAX_DRAG_STEPS, MAX_DRAG_STEPS);
    const next = acceptNumeric(dragStartValue + steps * config.step);
    if (next !== numericValue) {
      numericValue = next;
      rawText = encodedValue(next);
      syncDisplay();
      options.onChange(rawText);
    }
  }

  function releasePointerLock() {
    pointerLockPending = false;
    if (document.pointerLockElement === display) {
      try {
        document.exitPointerLock?.();
      } catch {
        // Ignore if lock was already released.
      }
    }
  }

  function requestPointerLock() {
    if (pointerLockAttempted || typeof display.requestPointerLock !== "function") return;
    pointerLockAttempted = true;
    pointerLockPending = true;
    try {
      const result = display.requestPointerLock() as unknown as Promise<void> | undefined;
      result?.catch?.(() => {
        pointerLockPending = false;
      });
    } catch {
      pointerLockPending = false;
    }
  }

  document.addEventListener("pointerlockchange", () => {
    const locked = document.pointerLockElement === display;
    pointerLockPending = false;
    if (locked && !dragging) {
      releasePointerLock();
    } else if (!locked && dragging) {
      // Re-anchor absolute drag offset if pointer lock exits mid-drag (e.g. Escape).
      dragStartX = lastClientX - accumulatedX;
    }
  }, { signal: options.signal });

  document.addEventListener("pointerlockerror", () => {
    pointerLockPending = false;
  }, { signal: options.signal });

  display.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    if (numericValue === null) {
      beginEdit();
      return;
    }
    event.preventDefault();
    dragging = true;
    dragPointerId = event.pointerId;
    dragStartValue = numericValue;
    dragStartX = event.clientX;
    lastClientX = event.clientX;
    accumulatedX = 0;
    moved = false;
    pointerLockAttempted = false;
    pointerLockPending = false;
    try {
      display.setPointerCapture(event.pointerId);
    } catch {
      // Ignore synthetic events without an active pointer.
    }
  }, { signal: options.signal });

  function onUnlockedMove(event: PointerEvent) {
    if (!dragging || event.pointerId !== dragPointerId) return;
    if (document.pointerLockElement === display) return;
    if (event.pointerType === "mouse" && (event.buttons & 1) === 0) {
      endDrag(event.clientX, false);
      return;
    }
    lastClientX = event.clientX;
    accumulatedX = event.clientX - dragStartX;
    if (!moved && Math.abs(accumulatedX) < DRAG_THRESHOLD_PIXELS) return;
    if (!moved) {
      moved = true;
      display.classList.add("dragging");
      if (event.pointerType === "mouse") requestPointerLock();
    }
    applyDrag();
  }

  window.addEventListener("pointermove", onUnlockedMove, { signal: options.signal });

  // Exclusively handle relative deltas while pointer lock is active (avoids double-counting with pointermove).
  document.addEventListener("mousemove", (event) => {
    if (!dragging || document.pointerLockElement !== display) return;
    if ((event.buttons & 1) === 0) {
      endDrag(lastClientX, false);
      return;
    }
    accumulatedX += event.movementX;
    if (!moved && Math.abs(accumulatedX) < DRAG_THRESHOLD_PIXELS) return;
    moved = true;
    applyDrag();
  }, { signal: options.signal });

  function endDrag(clientX: number, cancelled: boolean) {
    if (!dragging) return;
    dragging = false;
    display.classList.remove("dragging");
    releasePointerLock();
    try {
      if (display.hasPointerCapture(dragPointerId)) display.releasePointerCapture(dragPointerId);
    } catch {
      // Already released.
    }
    dragPointerId = -1;
    if (cancelled) return;
    if (!moved && Math.abs(clientX - dragStartX) < DRAG_THRESHOLD_PIXELS) {
      beginEdit();
    } else if (moved) {
      options.onCommit?.(rawText);
    }
  }

  window.addEventListener("pointerup", (event) => {
    if (dragging && event.pointerId === dragPointerId) endDrag(event.clientX, false);
  }, { signal: options.signal });

  display.addEventListener("pointercancel", (event) => {
    // Entering pointer lock releases pointer capture and fires pointercancel; keep the drag alive.
    if (pointerLockPending || document.pointerLockElement === display) return;
    if (event.pointerId === dragPointerId) endDrag(event.clientX, true);
  }, { signal: options.signal });

  // Release on window mouseup if pointer lock swallowed pointerup.
  window.addEventListener("mouseup", (event) => {
    if (dragging) endDrag(event.clientX, false);
  }, { signal: options.signal });

  // Keyboard support on display button
  display.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      beginEdit();
      return;
    }
    if (numericValue === null) return;
    let delta = 0;
    if (event.key === "ArrowRight" || event.key === "ArrowUp") delta = config.step;
    else if (event.key === "ArrowLeft" || event.key === "ArrowDown") delta = -config.step;
    else return;
    event.preventDefault();
    const next = acceptNumeric(numericValue + delta);
    if (next !== numericValue) {
      numericValue = next;
      rawText = encodedValue(next);
      syncDisplay();
      options.onChange(rawText);
      options.onCommit?.(rawText);
    }
  }, { signal: options.signal });

  options.signal.addEventListener("abort", releasePointerLock, { once: true });

  applyExternalValue(options.initial);

  return {
    element: root,
    focusTarget: display,
    configure(next) {
      if (next.min !== undefined) config.min = next.min;
      if (next.max !== undefined) config.max = next.max;
      if (next.step !== undefined && next.step > 0) config.step = next.step;
      if (next.suffix !== undefined) config.suffix = next.suffix;
      if (next.ranged !== undefined) config.ranged = next.ranged;
      if (next.digits !== undefined) config.digits = next.digits;
      if (next.title !== undefined) entry.title = next.title;
      syncDisplay();
    },
    setValue(text: string) {
      if (editing || dragging) return;
      applyExternalValue(text);
    },
    isEditing() {
      return editing;
    },
  };
}

export function defaultNumberConfig(): NumberPickerConfig {
  return {
    min: DEFAULT_MINIMUM,
    max: DEFAULT_MAXIMUM,
    step: 1,
    suffix: "",
    ranged: false,
    digits: 0,
  };
}
