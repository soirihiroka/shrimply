import { createColorPicker, type ColorPickerControl } from "./components/color-picker";
import { createNumberPicker, defaultNumberConfig, digitsForStep, type NumberPickerControl } from "./components/number-picker";

type EditorKind = "text" | "number" | "boolean" | "color" | "json";

export type ReflectedInput = {
  key: string;
  label: string;
  type: string;
  editor: EditorKind;
  default: string | null;
  color: string | null;
  range?: { min: number; max: number; step: number; default: number; value: number; suffix: string } | null;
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
    const label = document.createElement("label");
    label.htmlFor = id;
    const row = document.createElement("div");
    row.className = "ebi-input-row";
    row.dataset.editor = schema.editor;
    const control = document.createElement("div");
    control.className = "ebi-input-control";
    const field: Field = { schema, row, label };

    if (schema.editor === "color") {
      const colorPicker = createColorPicker({
        id,
        label: schema.label,
        initial: schema.color,
        withAlpha: true,
        signal,
        onChange(hex) {
          field.edited = hex;
          reset.disabled = false;
          changed();
        },
      });
      field.colorPicker = colorPicker;
      control.append(colorPicker.element);
    } else if (schema.editor === "number") {
      const config = schema.range
        ? {
            min: schema.range.min,
            max: schema.range.max,
            step: schema.range.step,
            suffix: schema.range.suffix,
            ranged: true,
            digits: digitsForStep(schema.range.step),
          }
        : defaultNumberConfig();
      const numberPicker = createNumberPicker({
        id,
        label: schema.label,
        title: schema.type,
        config,
        initial: defaultText(schema),
        signal,
        onChange(value) {
          field.edited = value;
          reset.disabled = false;
          changed();
        },
      });
      field.numberPicker = numberPicker;
      control.append(numberPicker.element);
    } else {
      const input = document.createElement("input");
      input.id = id;
      input.type = schema.editor === "boolean" ? "checkbox" : "text";
      if (schema.editor === "boolean") input.setAttribute("role", "switch");
      input.spellcheck = false;
      input.autocomplete = "off";
      field.input = input;
      input.addEventListener("input", () => {
        if (input.validity.badInput) return;
        const { editor } = field.schema;
        field.edited = editor === "boolean" ? String(input.checked) :
          input.value || (editor === "text" ? "" : undefined);
        reset.disabled = false;
        changed();
      }, { signal });
      control.append(input);
    }

    row.append(label, control);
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
          field.numberPicker.configure({
            min: schema.range.min,
            max: schema.range.max,
            step: schema.range.step,
            suffix: schema.range.suffix,
            ranged: true,
            digits: digitsForStep(schema.range.step),
            title: schema.type,
          });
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
          throw Object.assign(new Error(`Check the value for ${label}.`), { code: "InvalidOverride" });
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
