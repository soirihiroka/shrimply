export function closeDropdowns(except?: Node) {
  for (const dropdown of document.querySelectorAll<HTMLDetailsElement>(".adw-dropdown[open]")) {
    if (!except || !dropdown.contains(except)) dropdown.open = false;
  }
}

function dismissOpenDropdown() {
  const open = document.querySelector<HTMLDetailsElement>(".adw-dropdown[open]");
  if (!open) return false;
  open.open = false;
  open.querySelector<HTMLElement>("summary")?.focus({ preventScroll: true });
  return true;
}

export function initDropdowns(signal?: AbortSignal) {
  const options = signal ? { signal } : undefined;
  document.addEventListener("pointerdown", (event) => closeDropdowns(event.target as Node), options);
  document.addEventListener("focusin", (event) => closeDropdowns(event.target as Node), options);
  document.addEventListener("toggle", (event) => {
    const target = event.target;
    if (target instanceof HTMLDetailsElement && target.matches(".adw-dropdown[open]")) {
      closeDropdowns(target);
    }
  }, { capture: true, signal });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && dismissOpenDropdown()) {
      event.stopImmediatePropagation();
    }
  }, options);
}
