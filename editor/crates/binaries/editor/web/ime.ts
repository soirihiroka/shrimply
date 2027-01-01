// A canvas cannot start native composition. Keep the DOM editing surface
// empty between commits. Nori owns the selection, undo stack and rendering.
let canvas: HTMLCanvasElement;
let text: HTMLTextAreaElement;
let secret: HTMLInputElement;

export function install(
  target: HTMLCanvasElement,
  send: (text: string, commit: boolean) => void,
  fullscreen: (active: boolean) => void,
) {
  canvas = target;
  text = document.createElement("textarea");
  secret = document.createElement("input");
  secret.type = "password";
  const sync = () => fullscreen(document.fullscreenElement === canvas);
  document.addEventListener("fullscreenchange", sync);
  document.addEventListener("fullscreenerror", sync);
  // Moving focus internally should not dismiss a dropdown or cancel a drag.
  canvas.addEventListener(
    "blur",
    (e) => {
      if (e.relatedTarget === text || e.relatedTarget === secret) e.stopImmediatePropagation();
    },
    true,
  );
  for (const input of [text, secret]) {
    input.tabIndex = -1;
    input.autocomplete = "off";
    input.autocapitalize = "off";
    input.spellcheck = false;
    input.setAttribute("aria-label", canvas.getAttribute("aria-label") ?? "Shrimply");
    input.style.cssText =
      "position:fixed;width:1px;padding:0;border:0;opacity:0;pointer-events:none;resize:none;overflow:hidden;font-size:16px";
    document.body.append(input);
    let composing = false;
    input.addEventListener("compositionstart", () => {
      composing = true;
    });
    input.addEventListener("compositionupdate", (e) => {
      if (e instanceof CompositionEvent) send(e.data, false);
    });
    input.addEventListener("compositionend", (e) => {
      composing = false;
      input.value = "";
      if (e instanceof CompositionEvent) send(e.data, true);
    });
    input.addEventListener("input", (e) => {
      if (!(e instanceof InputEvent)) return;
      if (composing || e.isComposing) return;
      // Some engines follow compositionend with insertFromComposition.
      if (!e.inputType.includes("Composition") && input.value) send(input.value, true);
      input.value = "";
    });
    function forward(e: KeyboardEvent) {
      // Leave all candidate navigation and confirmation to the IME.
      if (composing || e.isComposing || e.keyCode === 229) return;
      if (e.key === "Dead" || e.key === "Process") return;
      // Alt shortcuts go to Nori. AltGraph still produces text in the input.
      if (e.key.length === 1 && !e.metaKey && ((!e.ctrlKey && !e.altKey) || e.getModifierState("AltGraph")))
        return;
      if (!canvas.dispatchEvent(new KeyboardEvent(e.type, e))) e.preventDefault();
    }
    input.onkeydown = input.onkeyup = forward;
    input.onbeforeinput = (e) => {
      if (composing || e.isComposing) return;
      // Virtual keyboards can send editing commands without a keydown.
      const keys: Record<string, string> = {
        deleteContentBackward: "Backspace",
        deleteContentForward: "Delete",
        insertLineBreak: "Enter",
      };
      const key = keys[e.inputType];
      if (key) {
        e.preventDefault();
        for (const type of ["keydown", "keyup"])
          canvas.dispatchEvent(new KeyboardEvent(type, { key, bubbles: true, cancelable: true }));
      }
    };
    input.onblur = (e) => {
      if (e.relatedTarget !== canvas && e.relatedTarget !== text && e.relatedTarget !== secret) {
        canvas.dispatchEvent(new FocusEvent("blur"));
      }
    };
  }
}

export function input_method(enabled: boolean, password: boolean, x: number, y: number, height: number) {
  if (!text) return;
  const input = password ? secret : text;
  const editing = document.activeElement === text || document.activeElement === secret;
  if (!enabled) {
    if (editing) canvas.focus({ preventScroll: true });
    return;
  }
  input.style.left = `${x}px`;
  input.style.top = `${y}px`;
  input.style.height = `${Math.max(1, height)}px`;
  if (document.activeElement === canvas || (editing && document.activeElement !== input))
    input.focus({ preventScroll: true });
}
