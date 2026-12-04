import { createComponent, escape, renderToString, ssr } from "@solidjs/web";
import { posix } from "node:path";
import { highlightCode } from "./highlight";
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
const repository = "https://github.com/soirihiroka/shrimply";
const discussion = "https://yapioca.com/thread/oxB4ibobSf-GU8BdisXgIg/";
const editBase = repository + "/edit/main/docs/source/";
const hostedDocsUrl = (path: string) => "/docs/" + path;
const attr = (text: string) => escape(text, true);
const template = (strings: TemplateStringsArray, ...nodes: unknown[]) => ssr([...strings], ...nodes);

async function icon(path: string) {
  const svg = await Bun.file(new URL(path, import.meta.url)).text();
  return ssr(`<span class="icon" aria-hidden="true">${svg.replace(/^<\?xml[^>]*>\s*/, "")}</span>`);
}

const adwaita = "../external/adwaita-icon-theme/Adwaita/symbolic/";
const [chevron, magnifier, pencil, appIcon, sidebarIcon, sourceIcon, installIcon, docsIcon, discussionIcon, copyIcon] = await Promise.all([
  icon(adwaita + "ui/pan-end-symbolic.svg"),
  icon(adwaita + "actions/system-search-symbolic.svg"),
  icon("../assets/icons/pencil-symbolic.svg"),
  icon("../assets/icons/dev.shrimply.Shrimply-symbolic.svg"),
  icon(adwaita + "actions/sidebar-show-symbolic.svg"),
  icon("../assets/icons/code-symbolic.svg"),
  icon(adwaita + "actions/document-save-symbolic.svg"),
  icon("../assets/icons/book-symbolic.svg"),
  icon(adwaita + "actions/chat-message-new-symbolic.svg"),
  icon(adwaita + "actions/edit-copy-symbolic.svg"),
]);

function SiteHeader({ docsUrl }: { docsUrl?: typeof hostedDocsUrl }) {
  const docs = docsUrl?.("index.html") ?? hostedDocsUrl("");
  const search = (docsUrl ?? hostedDocsUrl)("search.html");
  return template`<header class="site-header">
    ${docsUrl ? template`<button id="nav-toggle" type="button" aria-label="Documentation menu"
      aria-controls="sidebar" aria-expanded="false" hidden>${sidebarIcon}</button>` : ""}
    <a class="site-brand" href="/" aria-label="Shrimply"${docsUrl ? "" : ' aria-current="page"'}>
      ${appIcon}<span class="brand-label">Shrimply</span>
    </a>
    <nav aria-label="Main navigation">
      <a href="${attr(docs)}" aria-label="Docs"${docsUrl ? ' aria-current="true"' : ""}>${docsIcon}<span>Docs</span></a>
      <a href="${repository}" aria-label="GitHub">${sourceIcon}<span>GitHub</span></a>
    </nav>
    <button id="search-toggle" type="button" aria-label="Search documentation"
      aria-controls="header-search" aria-expanded="false" hidden>${magnifier}</button>
    <form class="header-search" id="header-search" action="${attr(search)}" role="search">
      ${magnifier}
      <input type="search" name="q" aria-label="Search documentation" placeholder="Search" enterkeyhint="search" required>
    </form>
  </header>`;
}

type DocumentProps = {
  title: string;
  docsUrl?: typeof hostedDocsUrl;
  head: ReturnType<typeof template>;
  children: ReturnType<typeof template>;
};

function SiteDocument({ title, docsUrl = hostedDocsUrl, head, children }: DocumentProps) {
  return template`<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${escape(title)}</title>
  <link rel="icon" href="${attr(docsUrl("_static/shrimply-symbolic.svg"))}" type="image/svg+xml">
  <link rel="stylesheet" href="${attr(docsUrl("_static/docs.css"))}">
  ${head}
</head>
<body><template id="copy-code-icon">${copyIcon}</template>${children}</body>
</html>`;
}

type Installation = { flatpak: string; homebrew: string; obtainium: string };

function Landing({ flatpak, homebrew, obtainium }: Installation) {
  const description = "Shrimply is a modern cross-platform, open-source nonlinear video editor for complex workflows.";
  const platforms = [
    { id: "linux", name: "Linux", steps: template`<pre><code class="language-bash">${ssr(highlightCode(flatpak, "bash"))}</code></pre>` },
    { id: "macos", name: "macOS", steps: template`<pre><code class="language-bash">${ssr(highlightCode(homebrew, "bash"))}</code></pre>` },
    { id: "windows", name: "Windows", steps: template`<p>Get the Windows ZIP from <a href="${repository}/releases">GitHub Releases</a>, extract it, and run <code>shrimply.exe</code>.</p>` },
    { id: "android", name: "Android", steps: template`<p>Install <a href="https://obtainium.imranr.dev">Obtainium</a>, then <a href="${attr(obtainium)}">add Shrimply</a>.</p>` },
    { id: "ios", name: "iOS", steps: template`<p>Coming soon.</p>` },
  ];
  return createComponent(SiteDocument, {
    title: "Shrimply",
    head: template`<meta name="description" content="${attr(description)}">
      <script defer src="${hostedDocsUrl("_static/install.js")}"></script>`,
    children: template`${createComponent(SiteHeader, {})}
  <main class="landing">
    <section class="landing-hero" aria-labelledby="landing-title">
      <div class="hero-intro">
        <div class="hero-heading">
          <img class="hero-icon" src="${hostedDocsUrl("_static/shrimply.svg")}" width="128" height="128" alt="">
          <h1 id="landing-title"><em>shimple</em> yet <em>powerful.</em></h1>
        </div>
        <p>${escape(description)}</p>
        <div class="hero-actions">
          <a class="action-link primary" href="#install">${installIcon}Install</a>
          <a class="action-link" href="${hostedDocsUrl("")}">${docsIcon}Documentation</a>
        </div>
      </div>
      <div class="hero-preview">
        <img class="landing-screenshot" src="${hostedDocsUrl("img/editor-overview.png")}" width="1150" height="791"
          alt="Shrimply editor showing the inspector, video preview, and multitrack timeline">
      </div>
    </section>
    <section class="landing-install" id="install" aria-labelledby="install-title">
      <h2 id="install-title">Install Shrimply</h2>
      <p>Shrimply is in pre-alpha.</p>
      <fieldset class="installation" aria-label="Installation platform">
        ${platforms.map(({ id, name, steps }) => template`
          <input type="radio" name="install-platform" id="install-${id}" aria-controls="install-${id}-instructions"${id === "linux" ? " checked" : ""}>
          <label for="install-${id}" id="install-${id}-label">${name}</label>
          <section class="install-panel" id="install-${id}-instructions" aria-labelledby="install-${id}-label">
            ${steps}
            ${id === "ios" ? "" : template`<a href="${hostedDocsUrl("editor/" + id + ".html")}">${name} guide</a>`}
          </section>`)}
      </fieldset>
    </section>
    <nav class="landing-links" aria-label="Project links">
      <a class="landing-card" href="${repository}">View source on GitHub${sourceIcon}</a>
      <a class="landing-card" href="${discussion}">Discussion${discussionIcon}</a>
    </nav>
  </main>
  <footer class="landing-footer">
    <nav aria-label="Footer navigation">
      <section>
        <h2>Documentation</h2>
        <ul>
          <li><a href="${hostedDocsUrl("")}">Overview</a></li>
          <li><a href="${hostedDocsUrl("ebi/quickstart.html")}">Ebi</a></li>
        </ul>
      </section>
      <section>
        <h2>Community</h2>
        <ul><li><a href="${discussion}">Discussion</a></li></ul>
      </section>
      <section>
        <h2>Project</h2>
        <ul>
          <li><a href="${repository}">GitHub</a></li>
          <li><a href="${hostedDocsUrl("extra/licenses.html")}">Licenses</a></li>
        </ul>
      </section>
    </nav>
  </footer>`,
  });
}

function Layout({ id, title, html, demos, headings, pages, searchIndex, previous, next }: Page) {
  const home = id === "index";
  const search = id === "search";
  const url = (path: string) => posix.relative(posix.dirname(id), path);
  const pageUrl = (page: string) => attr(url(page + ".html"));
  const pageTitle = (page: string) => escape(page === "index" ? "Home" : pages.get(page)!.title);
  const link = (page: string) => {
    const label = page.endsWith("/install") ? "Installation"
      : page.endsWith("/development") && page !== "extra/development" ? "Development"
      : pageTitle(page);
    return template`<a href="${pageUrl(page)}"${id === page ? ' aria-current="page"' : ""}>${label}</a>`;
  };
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

  return createComponent(SiteDocument, {
    title: home ? brand : title + " · " + brand,
    docsUrl: url,
    head: template`<meta property="og:title" content="${attr(title)}">
  <meta property="og:site_name" content="${brand}">
  <meta property="og:image" content="https://shrimply.pages.dev/docs/_static/shrimply.svg">
  <link rel="stylesheet" href="${attr(url("_ebi/playground.css"))}">
  ${demos ? template`<noscript><style>
    .ebi-example { display: none; }
    pre:has(> code[data-ebi-demo]) { display: block !important; }
  </style></noscript>` : ""}
  <script defer src="${attr(url("_static/browser.js"))}"
    onerror="document.documentElement.classList.add('ebi-load-failed')"></script>`,
    children: template`<a class="skip-link" href="#main">Skip to content</a>
  <div class="site">
    ${createComponent(SiteHeader, { docsUrl: url })}
    <aside class="sidebar" id="sidebar">
      <div class="sidebar-content">
        <nav class="site-nav" aria-label="Documentation">${navigation}</nav>
      </div>
    </aside>
    <div class="sidebar-scrim" aria-hidden="true"></div>
    <div id="page-content">
    ${search ? "" : template`<div class="toolbar">
      <a class="edit-link" rel="edit" href="${editBase + attr(encodeURI(id))}.md"
        aria-label="Edit this page" title="Edit this page">${pencil}</a>
    </div>`}
    ${!home && headings.length ? template`<aside class="toc">
      <details open>
        <summary>On this page${chevron}</summary>
        <nav aria-label="On this page">
          <ul>${headings.map(({ id, title, level }) => template`<li data-level="${level}"><a href="#${attr(encodeURIComponent(id))}">${escape(title)}</a></li>`)}</ul>
        </nav>
      </details>
    </aside>` : ""}
    <main id="main" tabindex="-1" data-page="${attr(id)}">
      ${search ? template`<h1>Search</h1>
        <p id="search-status" role="status"></p>
        <ol id="search-results"></ol>
        <script type="application/json" id="search-index">${searchIndex}</script>` : ssr(html!)}
      ${!home && (previous || next) ? template`<nav class="related" aria-label="Adjacent pages">
        ${previous ? pager("prev", previous, "Previous") : ""}
        ${next ? pager("next", next, "Next") : ""}
      </nav>` : ""}
    </main>
    </div>
  </div>`,
  });
}

const render = (component: () => ReturnType<typeof template>) =>
  "<!doctype html>\n" + renderToString(component, { noScripts: true });

export function renderPage(page: Page) {
  return render(() => createComponent(Layout, page));
}

export function renderLanding(installation: Installation) {
  return render(() => createComponent(Landing, installation));
}
