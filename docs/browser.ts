import { createRouter, intentPreload, query, useLocation, useNavigate } from "@solidjs/router";
import { createComponent, createMemo, createRenderEffect } from "solid-js";
import { render } from "@solidjs/web";
import { addCodeBlockCopy, updateCodeBlockLayout } from "../editor/crates/ebi/web/code-copy";
import { formatEbiTranscript, highlightSource } from "../editor/crates/ebi/web/code-highlight";
import { loadEbiRuntime, mountPlaygrounds } from "../editor/crates/ebi/web/playground";
import { closeHeaderControls, searchForm, searchInput } from "./header";

const script = document.currentScript as HTMLScriptElement | null;
const docsRoot = script ? new URL("../", script.src) : new URL("/docs/", location.href);
const locale = document.documentElement.dataset.locale ?? "";
const root = new URL(locale ? locale + "/" : "", docsRoot);
const playground = new URL("_ebi/", docsRoot);

function initToc(content: HTMLElement, signal: AbortSignal) {
  const toc = content.querySelector<HTMLDetailsElement>(".toc details");
  if (!toc) return;
  const desktop = matchMedia("(min-width: 82rem)");
  const links = [...toc.querySelectorAll<HTMLAnchorElement>("a")];
  const headings = links.map((link) => document.getElementById(decodeURIComponent(link.hash.slice(1)))!);
  toc.open = desktop.matches;
  desktop.addEventListener("change", () => { toc.open = desktop.matches; }, { signal });
  toc.addEventListener("click", (event) => {
    if (!desktop.matches && (event.target as Element).closest("a")) toc.open = false;
  }, { signal });
  const updateSection = () => {
    const atBottom = scrollY > 0 && scrollY + innerHeight >= document.documentElement.scrollHeight - 1;
    const active = atBottom ? headings.length - 1 : headings.findLastIndex((heading) => heading.getBoundingClientRect().top <= 96);
    links.forEach((link, index) => {
      if (index === active) link.setAttribute("aria-current", "location");
      else link.removeAttribute("aria-current");
    });
  };
  addEventListener("scroll", updateSection, { passive: true, signal });
  updateSection();
}

function initSearch(content: HTMLElement, search: string) {
  const results = content.querySelector<HTMLOListElement>("#search-results");
  if (!results) return;
  const status = content.querySelector<HTMLElement>("#search-status")!;
  const term = new URLSearchParams(search).get("q")?.trim() ?? "";
  searchInput.value = term;
  if (term) renderSearchResults(term, results, status);
}

let content = document.querySelector<HTMLElement>("#page-content")!;
let currentId = content.querySelector("main")!.dataset.page!;
let session = new AbortController();

const navigation = new Map<string, HTMLAnchorElement>();
for (const link of document.querySelectorAll<HTMLAnchorElement>(".site-nav a")) {
  navigation.set(link.pathname.slice(root.pathname.length, -5), link);
}

function pageId(url: URL) {
  if (url.origin !== root.origin || !url.pathname.startsWith(root.pathname)) return;
  const path = url.pathname.slice(root.pathname.length).replace(/\.html$/, "").replace(/\/$/, "");
  if (path === "index" || path === "search" || navigation.has(path)) return path;
  if (!path) return "index";
  if (navigation.has(path + "/index")) return path + "/index";
}

function prepareLinks(area: ParentNode, base: URL) {
  for (const link of area.querySelectorAll<HTMLAnchorElement>("a[href]")) {
    const href = link.getAttribute("href")!;
    if (href.startsWith("#")) {
      link.setAttribute("link", "");
      continue;
    }
    const url = new URL(href, base);
    link.href = url.href;
    if (!link.hasAttribute("hreflang") && pageId(url)) link.setAttribute("link", "");
  }
  for (const asset of area.querySelectorAll("[src]")) {
    const url = new URL(asset.getAttribute("src")!, base).href;
    if (asset.getAttribute("src") !== url) asset.setAttribute("src", url);
  }
  for (const form of area.querySelectorAll<HTMLFormElement>("form[action]")) {
    form.action = new URL(form.getAttribute("action")!, base).href;
  }
}

function activate(search: string) {
  initSearch(content, search);
  initToc(content, session.signal);
  addCodeBlockCopy(content);
  formatEbiBlocks(content, session.signal);
  mountPlaygrounds(content, playground, session.signal);
}

function formatEbiBlocks(content: HTMLElement, signal: AbortSignal) {
  const blocks = content.querySelectorAll<HTMLElement>("pre > code:is(.language-ebi, .language-ebi-repl)");
  if (!blocks.length) return;
  // Pages with only static samples need the Ebi runtime once a sample is near the viewport.
  const observer = new IntersectionObserver((entries) => {
    const visible = entries.filter(({ isIntersecting }) => isIntersecting);
    if (!visible.length) return;
    for (const { target } of visible) observer.unobserve(target);
    void loadEbiRuntime(playground).then((ebi) => {
      if (signal.aborted) return;
      for (const { target: code } of visible) {
        try {
          if (code.classList.contains("language-ebi-repl")) {
            const transcript = code.cloneNode(true) as Element;
            for (const prompt of transcript.querySelectorAll("[data-prompt]")) {
              prompt.replaceWith(prompt.getAttribute("data-prompt")!);
            }
            const html = formatEbiTranscript(ebi, transcript.textContent);
            if (html !== code.innerHTML) code.innerHTML = html;
          } else {
            const formatted = ebi.format_source(code.textContent);
            if (formatted === code.textContent) continue;
            code.innerHTML = highlightSource(ebi, formatted);
          }
          updateCodeBlockLayout(code.closest(".code-block")!, code.textContent);
        } catch (error) {
          console.warn("Could not format an Ebi documentation sample", error);
        }
      }
    }).catch((error) => {
      if (!signal.aborted) console.warn("Could not load the Ebi formatter", error);
    });
  }, { rootMargin: "160px 0px" });
  for (const code of blocks) observer.observe(code);
  signal.addEventListener("abort", () => observer.disconnect(), { once: true });
}

const initial = { id: currentId, content: content.cloneNode(true) as HTMLElement, title: document.title };
const base = new URL(initial.id + ".html", root);
for (const link of document.querySelectorAll<HTMLLinkElement>("head link[href]")) link.href = link.href;
for (const shell of document.querySelectorAll(".site-header, .sidebar")) {
  prepareLinks(shell, base);
}
prepareLinks(content, base);
activate(location.search);

const readPage = query(async (id: string) => {
  try {
    const response = await fetch(new URL(id + ".html", root), { mode: "same-origin" });
    if (!response.ok) return;
    const page = new DOMParser().parseFromString(await response.text(), "text/html");
    const content = page.querySelector<HTMLElement>("#page-content");
    if (content?.querySelector<HTMLElement>("main")?.dataset.page === id) {
      return { id, content: content!, title: page.title };
    }
  } catch {
    // The ordinary document navigation remains available.
  }
}, "docs-page");

function routeId(pathname: string) {
  return pageId(new URL(pathname, root));
}

if (root.protocol === "http:" || root.protocol === "https:") {
  const Router = createRouter({
    base: root.pathname,
    explicitLinks: true,
    preloadLinks: intentPreload({ delay: 80 }),
    singleFlight: false,
    routes: [{
      path: "/*page",
      preload({ location }) {
        const id = routeId(location.pathname);
        if (id && id !== initial.id) return readPage(id);
      },
    }],
  });

  render(() => createComponent(Router, {
    children() {
      const route = useLocation();
      const navigate = useNavigate();
      const page = createMemo(() => {
        const id = routeId(route.pathname);
        return id === initial.id ? initial : id ? readPage(id) : undefined;
      });
      createRenderEffect(() => [page(), route.search] as const, ([next, search], previous) => {
        if (!previous) return;
        closeHeaderControls();
        if (!next) {
          location.assign(route.pathname + search + route.hash);
          return;
        }
        if (next.id === currentId && next.id !== "search") return;
        session.abort();
        session = new AbortController();
        navigation.get(currentId)?.removeAttribute("aria-current");
        const activeLink = navigation.get(next.id);
        if (activeLink) {
          activeLink.setAttribute("aria-current", "page");
          const submenu = activeLink.nextElementSibling;
          if (submenu instanceof HTMLDetailsElement) submenu.open = true;
          for (let parent = activeLink.closest("details"); parent; parent = parent.parentElement?.closest("details") ?? null) {
            parent.open = true;
          }
        }
        currentId = next.id;
        const replacement = next.content.cloneNode(true) as HTMLElement;
        // Resolve assets before attaching the HTML, while the old URL may still be current.
        prepareLinks(replacement, new URL(next.id + ".html", root));
        content.replaceWith(replacement);
        content = replacement;
        document.title = next.title;
        activate(search);
        content.querySelector("main")!.focus({ preventScroll: true });
      });
      searchForm.addEventListener("submit", (event) => {
        event.preventDefault();
        const url = new URL(searchForm.action);
        url.searchParams.set("q", searchInput.value);
        navigate(url.pathname + url.search, { resolve: false });
      });
      return null;
    },
  }), document.createElement("div"));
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
      link.href = new URL(id + ".html", root).href;
      link.setAttribute("link", "");
      link.textContent = title;
      const preview = document.createElement("p");
      const start = Math.max(0, position - 50);
      const end = Math.min(text.length, start + 190);
      preview.textContent = (start ? "…" : "") + text.slice(start, end) + (end < text.length ? "…" : "");
      item.append(link, preview);
      results.append(item);
    }
    const countLabel = matches.length === 1 ? status.dataset.one : status.dataset.many;
    status.textContent = matches.length
      ? (countLabel ?? "{count} results").replace("{count}", String(matches.length))
      : (status.dataset.empty ?? "No results found.");
  } catch {
    status.textContent = status.dataset.unavailable ?? "Search is unavailable.";
  }
}
