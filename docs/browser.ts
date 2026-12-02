const menu = document.querySelector<HTMLButtonElement>("#nav-toggle")!;
menu.hidden = false;
menu.addEventListener("click", () => {
  menu.ariaExpanded = String(menu.ariaExpanded !== "true");
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && menu.ariaExpanded === "true") {
    menu.ariaExpanded = "false";
    menu.focus();
  }
});

const toc = document.querySelector<HTMLDetailsElement>(".toc details");
if (toc) {
  const desktop = matchMedia("(min-width: 82rem)");
  const links = [...toc.querySelectorAll<HTMLAnchorElement>("a")];
  const headings = links.map((link) => document.getElementById(decodeURIComponent(link.hash.slice(1)))!);
  toc.open = desktop.matches;
  desktop.addEventListener("change", () => { toc.open = desktop.matches; });
  toc.addEventListener("click", (event) => {
    if (!desktop.matches && (event.target as Element).closest("a")) toc.open = false;
  });
  const updateSection = () => {
    const atBottom = scrollY > 0 && scrollY + innerHeight >= document.documentElement.scrollHeight - 1;
    const active = atBottom ? headings.length - 1 : headings.findLastIndex((heading) => heading.getBoundingClientRect().top <= 96);
    links.forEach((link, index) => {
      if (index === active) link.setAttribute("aria-current", "location");
      else link.removeAttribute("aria-current");
    });
  };
  addEventListener("scroll", updateSection, { passive: true });
  updateSection();
}

const form = document.querySelector<HTMLFormElement>(".search-form");
if (form) {
  const input = form.querySelector<HTMLInputElement>('input[type="search"]')!;
  const results = document.querySelector<HTMLOListElement>("#search-results")!;
  const status = document.querySelector<HTMLElement>("#search-status")!;
  const query = new URLSearchParams(location.search).get("q")?.trim() ?? "";
  input.value = query;
  if (query) renderSearchResults(query, results, status);
}

function renderSearchResults(query: string, results: HTMLOListElement, status: HTMLElement) {
  type Entry = { id: string; title: string; text: string };
  const terms = query.toLowerCase().split(/\s+/);
  try {
    const index: Entry[] = JSON.parse(document.querySelector("#search-index")!.textContent!);
    const matches = index.flatMap(({ id, title, text }) => {
      const haystack = text.toLowerCase();
      if (!terms.every((term) => haystack.includes(term))) return [];
      const titleText = title.toLowerCase();
      const priority = terms.filter((term) => titleText.includes(term)).length;
      const position = Math.min(...terms.map((term) => haystack.indexOf(term)));
      return [{ id, title, text, position, priority }];
    }).sort((a, b) => b.priority - a.priority || a.position - b.position);
    for (const { id, title, text, position } of matches) {
      const item = document.createElement("li");
      const link = document.createElement("a");
      link.href = id + ".html";
      link.textContent = title;
      const preview = document.createElement("p");
      const start = Math.max(0, position - 50);
      const end = Math.min(text.length, start + 190);
      preview.textContent = (start ? "…" : "") + text.slice(start, end) + (end < text.length ? "…" : "");
      item.append(link, preview);
      results.append(item);
    }
    status.textContent = matches.length ? matches.length + (matches.length === 1 ? " result" : " results") : "No results found.";
  } catch {
    status.textContent = "Search is unavailable.";
  }
}
