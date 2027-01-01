import { closeDropdowns, initDropdowns } from "./dropdown";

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

export function closeHeaderControls() {
  closeExpanded();
  closeDropdowns();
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

initDropdowns();

function dismissOutside(event: Event) {
  const target = event.target as Node;
  const inDropdown = target instanceof Element && Boolean(target.closest(".adw-dropdown"));
  if (expanded && (inDropdown || (!header.contains(target) && !(expanded === menu && sidebar?.contains(target))))) {
    closeExpanded();
  }
}

document.addEventListener("focusin", dismissOutside);
document.addEventListener("pointerdown", dismissOutside);
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || !expanded) return;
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
