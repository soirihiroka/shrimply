import { createComponent, escape, renderToString, ssr } from "@solidjs/web";
import { posix } from "node:path";
import { children, pageTree, sections } from "./navigation";

export type Heading = { id: string; title: string; level: number };

type Page = {
  id: string;
  title: string;
  html?: string;
  demos?: boolean;
  searchIndex?: string;
  headings: Heading[];
  pages: ReadonlyMap<string, { title: string }>;
  previous?: string;
  next?: string;
};

const brand = "Shrimply Documentation";
const editBase = "https://github.com/soirihiroka/shrimply/edit/main/docs/source/";
const attr = (text: string) => escape(text, true);
const template = (strings: TemplateStringsArray, ...nodes: unknown[]) => ssr([...strings], ...nodes);

async function icon(path: string) {
  const svg = await Bun.file(new URL(path, import.meta.url)).text();
  return ssr(`<span class="icon" aria-hidden="true">${svg.replace(/^<\?xml[^>]*>\s*/, "")}</span>`);
}

const adwaita = "../external/adwaita-icon-theme/Adwaita/symbolic/";
const [chevron, magnifier, pencil] = await Promise.all([
  icon(adwaita + "ui/pan-end-symbolic.svg"),
  icon(adwaita + "actions/system-search-symbolic.svg"),
  icon("../assets/icons/pencil-symbolic.svg"),
]);

function Layout({ id, title, html, demos, headings, pages, searchIndex, previous, next }: Page) {
  const home = id === "index";
  const search = id === "search";
  const url = (path: string) => posix.relative(posix.dirname(id), path);
  const pageUrl = (page: string) => attr(url(page + ".html"));
  const pageTitle = (page: string) => escape(page === "index" ? "Home" : pages.get(page)!.title);
  const link = (page: string) => template`<a href="${pageUrl(page)}"${id === page ? ' aria-current="page"' : ""}>${pageTitle(page)}</a>`;
  const favicon = attr(url("_static/shrimply-symbolic.svg"));
  const pager = (rel: string, page: string, label: string) => template`
    <a rel="${rel}" href="${pageUrl(page)}">
      ${chevron}<span><small>${label}</small>${pageTitle(page)}</span>
    </a>`;

  function navItem(page: string): ReturnType<typeof template> {
    const subpages = children[page];
    return subpages ? template`<li class="branch">
      ${link(page)}
      <details${pageTree(page).includes(id) ? " open" : ""}>
        <summary aria-label="Subpages of ${attr(pages.get(page)!.title)}">${chevron}</summary>
        <ul>${subpages.map(navItem)}</ul>
      </details>
    </li>` : template`<li>${link(page)}</li>`;
  }

  const navigation = sections.map((section) => template`
    <p class="nav-caption">${escape(section.title)}</p>
    <ul>${section.pages.map(navItem)}</ul>`);

  return template`<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${escape(home ? brand : title + " · " + brand)}</title>
  <meta property="og:title" content="${attr(title)}">
  <meta property="og:site_name" content="${brand}">
  <meta property="og:image" content="https://shrimply.pages.dev/_static/shrimply.svg">
  <link rel="icon" href="${favicon}" type="image/svg+xml">
  <link rel="stylesheet" href="${attr(url("_static/docs.css"))}">
  <link rel="stylesheet" href="${attr(url("_ebi/playground.css"))}">
  ${demos ? template`<noscript><style>
    .ebi-example { display: none; }
    pre:has(> code[data-ebi-demo]) { display: block !important; }
  </style></noscript>` : ""}
  <script defer src="${attr(url("_static/browser.js"))}"
    onerror="document.documentElement.classList.add('ebi-load-failed')"></script>
</head>
<body>
  <a class="skip-link" href="#main">Skip to content</a>
  <div class="site">
    <header class="mobile-header">
      <button id="nav-toggle" type="button" aria-controls="sidebar" aria-expanded="false" hidden>Menu</button>
      <a href="${pageUrl("index")}">${brand}</a>
    </header>
    <aside class="sidebar" id="sidebar">
      <div class="sidebar-content">
        <a class="brand" href="${pageUrl("index")}">${brand}</a>
        <form class="sidebar-search" action="${pageUrl("search")}" role="search">
          ${magnifier}
          <input type="search" name="q" aria-label="Search documentation" placeholder="Search" required>
        </form>
        <nav class="site-nav" aria-label="Documentation">${navigation}</nav>
      </div>
    </aside>
    <div id="page-content">
    ${search ? "" : template`<div class="toolbar">
      <a class="edit-link" rel="edit" href="${editBase + attr(encodeURI(id))}.md"
        aria-label="Edit this page" title="Edit this page">${pencil}</a>
    </div>`}
    ${!home && headings.length ? template`<aside class="toc">
      <details open>
        <summary>On this page</summary>
        <nav aria-label="On this page">
          <ul>${headings.map(({ id, title, level }) => template`<li data-level="${level}"><a href="#${attr(encodeURIComponent(id))}">${escape(title)}</a></li>`)}</ul>
        </nav>
      </details>
    </aside>` : ""}
    <main id="main" tabindex="-1" data-page="${attr(id)}" class="${home ? "home" : ""}">
      ${search ? template`<h1>Search</h1>
        <form class="search-form" action="${pageUrl("search")}" role="search">
          <input type="search" name="q" aria-label="Search documentation" placeholder="Search documentation" required>
          <button type="submit">Search</button>
        </form>
        <p id="search-status" role="status"></p>
        <ol id="search-results"></ol>
        <script type="application/json" id="search-index">${searchIndex}</script>` : ssr(html!)}
      ${previous || next ? template`<nav class="related" aria-label="Adjacent pages">
        ${previous ? pager("prev", previous, "Previous") : ""}
        ${next ? pager("next", next, "Next") : ""}
      </nav>` : ""}
    </main>
    </div>
  </div>
</body>
</html>`;
}

export function renderPage(page: Page) {
  return "<!doctype html>\n" + renderToString(() => createComponent(Layout, page), { noScripts: true });
}
