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
  input: HTMLInputElement;
  picker?: HTMLInputElement;
  suffix?: HTMLElement;
  edited?: string;
};

let nextId = 0;

function decimalText(text: string) {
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

function defaultText({ default: value, editor, color, range }: ReflectedInput) {
  if (range) return String(range.default);
  if (editor === "color") return color ?? "";
  if (!value) return "";
  return editor !== "json" && value.startsWith('"') ? JSON.parse(value) as string : value;
}

export function reflectionFields(section: HTMLElement, signal: AbortSignal, changed: () => void) {
  const rows = section.querySelector(".ebi-input-list")!;
  const reset = section.querySelector<HTMLButtonElement>("button")!;
  const fields = new Map<string, Field>();

  function write(field: Field) {
    const { input, picker, schema } = field;
    const value = field.edited === undefined ? defaultText(schema) :
      schema.range ? String(schema.range.value) : field.edited;
    if (schema.editor === "boolean") {
      input.checked = value === "true";
    } else if (input.value !== value) {
      input.value = value;
    }
    if (picker && schema.color) picker.value = schema.color.slice(0, 7);
  }

  function makeField(schema: ReflectedInput): Field {
    const label = document.createElement("label");
    const row = document.createElement("div");
    row.className = "ebi-input-row";
    row.dataset.editor = schema.editor;
    const control = document.createElement("div");
    control.className = "ebi-input-control";
    const input = document.createElement("input");
    input.id = `ebi-input-${nextId++}`;
    label.htmlFor = input.id;
    input.type = schema.range ? "number" : schema.editor === "boolean" ? "checkbox" : "text";
    if (schema.editor === "boolean") input.setAttribute("role", "switch");
    input.spellcheck = false;
    input.autocomplete = "off";
    const field: Field = { schema, row, label, input };
    input.addEventListener("input", () => {
      if (input.validity.badInput) return;
      const { editor, range } = field.schema;
      field.edited = editor === "boolean" ? String(input.checked) :
        range && input.value ? decimalText(input.value) + range.suffix :
        input.value || (editor === "text" ? "" : undefined);
      if (field.picker && /^#[\da-f]{6}(?:[\da-f]{2})?$/i.test(input.value)) {
        field.picker.value = input.value.slice(0, 7);
      }
      reset.disabled = false;
      changed();
    }, { signal });
    if (schema.editor === "color") {
      const picker = document.createElement("input");
      picker.type = "color";
      field.picker = picker;
      picker.addEventListener("input", () => {
        const current = /^#[\da-f]{6}(?:[\da-f]{2})?$/i.test(input.value) ? input.value : field.schema.color;
        field.edited = input.value = picker.value + (current?.slice(7) ?? "");
        reset.disabled = false;
        changed();
      }, { signal });
      control.append(picker);
    }
    control.append(input);
    if (schema.range) {
      field.suffix = document.createElement("span");
      control.append(field.suffix);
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
      field.input.title = schema.type;
      if (schema.range) {
        field.input.min = String(schema.range.min);
        field.input.max = String(schema.range.max);
        field.input.step = String(schema.range.step);
        field.suffix!.textContent = schema.range.suffix;
        field.suffix!.hidden = !schema.range.suffix;
      }
      if (field.picker) field.picker.setAttribute("aria-label", `Choose ${schema.label.toLowerCase()}`);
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
