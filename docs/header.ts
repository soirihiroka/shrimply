const header = document.querySelector<HTMLElement>(".site-header")!;
const layout = header.parentElement!;
const menu = header.querySelector<HTMLButtonElement>("#nav-toggle");
const searchToggle = header.querySelector<HTMLButtonElement>("#search-toggle")!;
const sidebar = document.getElementById("sidebar");
export const searchForm = header.querySelector<HTMLFormElement>("#header-search")!;
export const searchInput = searchForm.querySelector<HTMLInputElement>('input[type="search"]')!;
let expanded: HTMLButtonElement | undefined;

function closeExpanded() {
  if (!expanded) return;
  expanded.ariaExpanded = "false";
  expanded = undefined;
}

function closeLanguagePickers(except?: Node) {
  for (const picker of document.querySelectorAll<HTMLDetailsElement>(".language-picker[open]")) {
    if (!except || !picker.contains(except)) picker.open = false;
  }
}

export function closeHeaderControls() {
  closeExpanded();
  closeLanguagePickers();
}

for (const toggle of [menu, searchToggle]) {
  if (!toggle) continue;
  toggle.hidden = false;
  toggle.addEventListener("click", () => {
    toggle.dataset.interacted = "";
    const open = expanded !== toggle;
    closeHeaderControls();
    if (!open) return;
    expanded = toggle;
    toggle.ariaExpanded = "true";
    if (toggle === searchToggle) searchInput.focus({ preventScroll: true });
  });
}

function dismissOutside(event: Event) {
  const target = event.target as Node;
  const inPicker = target instanceof Element && Boolean(target.closest(".language-picker"));
  if (expanded && (inPicker || (!header.contains(target) && !(expanded === menu && sidebar?.contains(target))))) {
    closeExpanded();
  }
  closeLanguagePickers(target);
}

document.addEventListener("focusin", dismissOutside);
document.addEventListener("pointerdown", dismissOutside);
document.addEventListener("click", (event) => {
  if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
  const link = (event.target as Element | null)?.closest<HTMLAnchorElement>(".language-menu a");
  if (!link || (!location.search && !location.hash)) return;
  const destination = new URL(link.href);
  if (location.search && !destination.search) destination.search = location.search;
  if (location.hash && !destination.hash) destination.hash = location.hash;
  if (destination.href !== link.href) {
    event.preventDefault();
    location.assign(destination.href);
  }
});
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  const openPicker = document.querySelector<HTMLDetailsElement>(".language-picker[open]");
  if (openPicker) {
    openPicker.open = false;
    openPicker.querySelector<HTMLElement>("summary")?.focus({ preventScroll: true });
    return;
  }
  if (!expanded) return;
  const toggle = expanded;
  closeExpanded();
  toggle.focus({ preventScroll: true });
});

const scroller = document.scrollingElement!;
const scrollPosition = () => Math.max(0, Math.min(scrollY, scroller.scrollHeight - innerHeight));
let previous = scrollPosition();
let height = 0;
let offset = 0;

function updateHeader() {
  const position = scrollPosition();
  offset = Math.min(height, position, Math.max(0, offset + position - previous));
  previous = position;
  layout.style.setProperty("--header-offset", offset + "px");
  header.toggleAttribute("data-scrolled", position > 0);
  header.toggleAttribute("data-hidden", offset === height);
}

function sizeHeader() {
  if (expanded && !expanded.getClientRects().length) closeExpanded();
  height = header.getBoundingClientRect().height;
  layout.style.setProperty("--header-height", height + "px");
  updateHeader();
}

header.dataset.scrollable = "";
sizeHeader();
new ResizeObserver(sizeHeader).observe(header);
addEventListener("scroll", updateHeader, { passive: true });
