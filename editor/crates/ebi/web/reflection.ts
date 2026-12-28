import { tr } from "./messages";
import { createColorPicker, type ColorPickerControl } from "./components/color-picker";
import { createNumberPicker, defaultNumberConfig, digitsForStep, type NumberPickerControl } from "./components/number-picker";
import { el } from "./dom";

type EditorKind = "text" | "number" | "boolean" | "color" | "json";

export type ReflectedInput = {
  key: string;
  label: string;
  type: string;
  editor: EditorKind;
  default: string | null;
  color: string | null;
  range?: {
    min: number | null;
    max: number | null;
    step: number | null;
    default: number;
    value: number;
    suffix: string;
  } | null;
};

type Field = {
  schema: ReflectedInput;
  row: HTMLElement;
  label: HTMLLabelElement;
  input?: HTMLInputElement;
  colorPicker?: ColorPickerControl;
  numberPicker?: NumberPickerControl;
  edited?: string;
};

let nextId = 0;

function numberConfig(range: ReflectedInput["range"]) {
  const defaults = defaultNumberConfig();
  if (!range) return defaults;
  const step = range.step ?? defaults.step;
  return {
    min: range.min ?? -Number.MAX_SAFE_INTEGER,
    max: range.max ?? Number.MAX_SAFE_INTEGER,
    step,
    suffix: range.suffix,
    ranged: true,
    digits: range.step === null ? defaults.digits : digitsForStep(step),
  };
}

function defaultText({ default: value, editor, color, range }: ReflectedInput) {
  if (range) return String(range.default) + range.suffix;
  if (editor === "color") return color ?? "";
  if (!value) return "";
  return editor !== "json" && value.startsWith('"') ? JSON.parse(value) as string : value;
}

export function reflectionFields(section: HTMLElement, signal: AbortSignal, changed: () => void) {
  const rows = section.querySelector(".ebi-input-list")!;
  const reset = section.querySelector<HTMLButtonElement>("button")!;
  const fields = new Map<string, Field>();

  function write(field: Field) {
    const { input, colorPicker, numberPicker, schema } = field;
    const value = field.edited === undefined ? defaultText(schema) :
      schema.range ? String(schema.range.value) + schema.range.suffix : field.edited;
    if (colorPicker) {
      colorPicker.setColor(schema.color ?? value);
    } else if (numberPicker) {
      numberPicker.setValue(value);
    } else if (input) {
      if (schema.editor === "boolean") {
        input.checked = value === "true";
      } else if (input.value !== value) {
        input.value = value;
      }
    }
  }

  function makeField(schema: ReflectedInput): Field {
    const id = `ebi-input-${nextId++}`;
    const label = el("label", undefined, { htmlFor: id });
    const control = el("div", "ebi-input-control");
    const row = el("div", "ebi-input-row", undefined, label, control);
    row.dataset.editor = schema.editor;
    const field: Field = { schema, row, label };
    const onValue = (value: string | undefined) => {
      field.edited = value;
      reset.disabled = false;
      changed();
    };

    if (schema.editor === "color") {
      field.colorPicker = createColorPicker({
        id,
        label: schema.label,
        initial: schema.color,
        withAlpha: true,
        signal,
        onChange: onValue,
      });
      control.append(field.colorPicker.element);
    } else if (schema.editor === "number") {
      field.numberPicker = createNumberPicker({
        id,
        label: schema.label,
        title: schema.type,
        config: numberConfig(schema.range),
        initial: defaultText(schema),
        signal,
        onChange: onValue,
      });
      control.append(field.numberPicker.element);
    } else {
      const input = el("input", undefined, {
        id,
        type: schema.editor === "boolean" ? "checkbox" : "text",
        role: schema.editor === "boolean" ? "switch" : undefined,
        spellcheck: false,
        autocomplete: "off",
      });
      field.input = input;
      input.addEventListener("input", () => {
        if (input.validity.badInput) return;
        const { editor } = field.schema;
        onValue(editor === "boolean" ? String(input.checked) : input.value || (editor === "text" ? "" : undefined));
      }, { signal });
      control.append(input);
    }

    return field;
  }

  function update(inputs: ReflectedInput[], edits: Map<string, string>) {
    const keys = new Set(inputs.map(({ key }) => key));
    for (const [key, field] of fields) {
      if (!keys.has(key)) {
        field.row.remove();
        fields.delete(key);
      }
    }
    for (const [index, schema] of inputs.entries()) {
      let field = fields.get(schema.key);
      if (!field || field.schema.editor !== schema.editor || !!field.schema.range !== !!schema.range) {
        field?.row.remove();
        field = makeField(schema);
        fields.set(schema.key, field);
      }
      field.schema = schema;
      field.label.textContent = schema.label;
      if (field.input) field.input.title = schema.type;
      if (field.colorPicker) field.colorPicker.setLabel(schema.label);
      if (field.numberPicker) {
        if (schema.range) {
          field.numberPicker.configure({ ...numberConfig(schema.range), title: schema.type });
        } else {
          field.numberPicker.configure({ ranged: false, title: schema.type });
        }
      }
      field.edited = edits.get(schema.key);
      write(field);
      if (rows.children[index] !== field.row) rows.insertBefore(field.row, rows.children[index] ?? null);
    }
    reset.disabled = edits.size === 0;
    section.hidden = inputs.length === 0;
  }

  function read() {
    const edits = new Map<string, string>();
    for (const [key, field] of fields) {
      if (field.edited !== undefined) edits.set(key, field.edited);
    }
    return edits;
  }

  function compatible(inputs: ReflectedInput[], edits: Map<string, string>) {
    return new Map(inputs.flatMap(({ key, type }) => {
      const value = edits.get(key);
      return value !== undefined && fields.get(key)?.schema.type === type ? [[key, value] as const] : [];
    }));
  }

  function encode(edits: Map<string, string>) {
    return "{" + [...edits].map(([key, text]) => {
      const { editor, label } = fields.get(key)!.schema;
      let value = text;
      if (editor === "text" || editor === "color") {
        value = JSON.stringify(text);
      } else if (editor === "number") {
        // Pass decimal literals through intact so Ebi can parse them exactly.
        const decimal = /^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?$/;
        const literal = text.trim();
        value = decimal.test(literal) ? literal : JSON.stringify(literal);
      } else if (editor === "json") {
        try {
          JSON.parse(text);
        } catch {
          throw Object.assign(new Error(tr("Check the value for {label}.", { label })), { code: "InvalidOverride" });
        }
      }
      return JSON.stringify(key) + ":" + value;
    }).join(",") + "}";
  }

  reset.addEventListener("click", () => {
    for (const field of fields.values()) {
      field.edited = undefined;
      write(field);
    }
    reset.disabled = true;
    changed();
  }, { signal });

  return { update, read, compatible, encode };
}
