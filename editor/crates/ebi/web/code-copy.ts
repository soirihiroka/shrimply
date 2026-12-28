import { markupText, messages, tr } from "./messages";

export function copyCodeMarkup(table = messages) {
  const label = markupText(table, "Copy Code");
  return `<span class="copy-code">
  <button type="button" title="${label}" aria-label="${label}"><svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="16px" height="16px" viewBox="0 0 16 16"><path fill="currentColor" d="M0 3c0-1.644531 1.355469-3 3-3h5c1.644531 0 3 1.355469 3 3 0 .550781-.449219 1-1 1s-1-.449219-1-1c0-.570312-.429688-1-1-1H3c-.570312 0-1 .429688-1 1v5c0 .570312.429688 1 1 1 .550781 0 1 .449219 1 1s-.449219 1-1 1c-1.644531 0-3-1.355469-3-3zm5 5c0-1.644531 1.355469-3 3-3h5c1.644531 0 3 1.355469 3 3v5c0 1.644531-1.355469 3-3 3H8c-1.644531 0-3-1.355469-3-3zm2 0v5c0 .570312.429688 1 1 1h5c.570312 0 1-.429688 1-1V8c0-.570312-.429688-1-1-1H8c-.570312 0-1 .429688-1 1m0 0"/></svg></button>
  <span class="copy-code-status" role="status"></span>
</span>`;
}

export function bindCodeCopy(control: HTMLElement, source: () => string, signal?: AbortSignal) {
  const button = control.querySelector("button")!;
  const status = control.querySelector<HTMLElement>(".copy-code-status")!;
  let timeout: ReturnType<typeof setTimeout> | undefined;
  button.addEventListener("click", async () => {
    let message = tr("Copied");
    try {
      await navigator.clipboard.writeText(source());
    } catch {
      message = tr("Couldn’t copy");
    }
    if (signal?.aborted) return;
    status.textContent = message;
    clearTimeout(timeout);
    timeout = setTimeout(() => { status.textContent = ""; }, 1800);
  }, { signal });
}

function copyCode(source: () => string) {
  const markup = document.createElement("template");
  markup.innerHTML = copyCodeMarkup();
  const control = markup.content.firstElementChild as HTMLElement;
  bindCodeCopy(control, source);
  return control;
}

export function addCodeBlockCopy(root: ParentNode) {
  for (const code of root.querySelectorAll("pre > code")) {
    if (code.closest(".ebi-editor")) continue;
    const block = code.parentElement!;
    const wrapper = document.createElement("div");
    wrapper.className = "code-block";
    wrapper.toggleAttribute("data-single-line", !code.textContent.trimEnd().includes("\n"));
    const copy = copyCode(() => {
      const source = code.textContent;
      return code.classList.contains("language-console") ? source.replace(/\n$/, "") : source;
    });
    block.replaceWith(wrapper);
    wrapper.append(block, copy);
  }
}
