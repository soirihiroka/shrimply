export function copyCode(source: () => string, signal?: AbortSignal) {
  const control = document.createElement("span");
  control.className = "copy-code";
  const button = document.createElement("button");
  button.type = "button";
  button.title = "Copy code";
  button.setAttribute("aria-label", button.title);
  button.append(document.querySelector<HTMLTemplateElement>("#copy-code-icon")!.content.cloneNode(true));
  const status = document.createElement("span");
  status.className = "copy-code-status";
  status.setAttribute("role", "status");
  control.append(button, status);

  let timeout: ReturnType<typeof setTimeout> | undefined;
  button.addEventListener("click", async () => {
    let message = "Copied";
    try {
      await navigator.clipboard.writeText(source());
    } catch {
      message = "Couldn’t copy";
    }
    if (signal?.aborted) return;
    status.textContent = message;
    clearTimeout(timeout);
    timeout = setTimeout(() => { status.textContent = ""; }, 1800);
  }, { signal });
  return control;
}

export function addCodeBlockCopy(root: ParentNode) {
  for (const code of root.querySelectorAll("pre > code")) {
    const block = code.parentElement!;
    const source = code.textContent ?? "";
    const wrapper = document.createElement("div");
    wrapper.className = "code-block";
    wrapper.toggleAttribute("data-single-line", !source.trimEnd().includes("\n"));
    const text = code.classList.contains("language-console") ? source.replace(/\n$/, "") : source;
    const copy = copyCode(() => text);
    block.replaceWith(wrapper);
    wrapper.append(block, copy);
  }
}
