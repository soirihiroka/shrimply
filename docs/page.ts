import { createComponent, escape, renderToString, ssr } from "@solidjs/web";
import { posix } from "node:path";
import { highlightCode } from "./highlight";
import { defaultLocale, localeInfo, localePrefix, locales, messages, type LocaleCode } from "./locales";
import { children, pageTree, sections } from "./navigation";

export type Heading = { id: string; title: string; level: number };

type Page = {
  locale: LocaleCode;
  id: string;
  title: string;
  html?: string;
  searchIndex?: string;
  headings: Heading[];
  pages: ReadonlyMap<string, { title: string }>;
  previous?: string;
  next?: string;
};

const origin = "https://shrimply.pages.dev";
const localeFont: Partial<Record<LocaleCode, string>> = {
  ja: "Noto+Sans+JP:wght@400..800",
  "zh-CN": "Noto+Sans+SC:wght@400..800",
  "zh-TW": "Noto+Sans+TC:wght@400..800",
  ko: "Noto+Sans+KR:wght@400..800",
  ar: "Noto+Sans+Arabic:wght@400..800",
};

function webfontStylesheet(locale: LocaleCode) {
  const families = ["Inter:wght@400..800", "JetBrains+Mono:wght@400..700"];
  const scriptFont = localeFont[locale];
  if (scriptFont) families.push(scriptFont);
  return "https://fonts.googleapis.com/css2?" + families.map((f) => "family=" + f).join("&") + "&display=swap";
}
const repository = "https://github.com/soirihiroka/shrimply";
const discussion = "https://yapioca.com/thread/oxB4ibobSf-GU8BdisXgIg/";
const hostedDocsUrl = (path: string) => "/docs/" + path;
const attr = (text: string) => escape(text, true);
const template = (strings: TemplateStringsArray, ...nodes: unknown[]) => ssr([...strings], ...nodes);

async function icon(path: string) {
  let svg = (await Bun.file(new URL(path, import.meta.url)).text())
    .replace(/^<\?xml[^>]*>\s*/, "")
    .replace(/<metadata[\s\S]*?<\/metadata>\s*/g, "")
    .replace(/<defs\b[^>]*>\s*<\/defs>\s*/g, "");
  svg = svg
    .replace(/\s+id="([^"]*)"/g, (match, id: string) => (id && svg.includes(`#${id}`) ? match : ""))
    .replace(/<svg\b([^>]*)>/, (tag, attrs: string) => {
      if (/(?:^|\s)viewBox=/.test(attrs)) return tag;
      const width = attrs.match(/(?:^|\s)width="([\d.]+)(?:px)?"/)?.[1];
      const height = attrs.match(/(?:^|\s)height="([\d.]+)(?:px)?"/)?.[1];
      return width && height ? `<svg viewBox="0 0 ${width} ${height}"${attrs}>` : tag;
    });
  return ssr(`<span class="icon" aria-hidden="true">${svg}</span>`);
}

const adwaita = "../external/adwaita-icon-theme/Adwaita/symbolic/";
const iconDevelopmentKit = "../external/icon-development-kit/icons/";
const [chevron, magnifier, pencil, appIcon, sidebarIcon, sourceIcon, installIcon, docsIcon, discussionIcon, translateIcon] = await Promise.all([
  icon(adwaita + "ui/pan-end-symbolic.svg"),
  icon(adwaita + "actions/system-search-symbolic.svg"),
  icon(iconDevelopmentKit + "pencil.svg"),
  icon("../assets/icons/dev.shrimply.Shrimply-symbolic.svg"),
  icon(adwaita + "actions/sidebar-show-symbolic.svg"),
  icon(iconDevelopmentKit + "code.svg"),
  icon(adwaita + "actions/document-save-symbolic.svg"),
  icon(iconDevelopmentKit + "book.svg"),
  icon(adwaita + "actions/chat-message-new-symbolic.svg"),
  icon(iconDevelopmentKit + "translate.svg"),
]);

function LanguagePicker({ locale, localeUrl, label }: {
  locale: LocaleCode;
  localeUrl: (code: LocaleCode) => string;
  label: string;
}) {
  return template`<details class="language-picker">
    <summary class="language-toggle" aria-label="${attr(label)}" title="${attr(label)}">${translateIcon}</summary>
    <ul class="language-menu">
      ${locales.map((item) => template`<li><a href="${attr(localeUrl(item.code))}" hreflang="${item.code}" lang="${item.code}"${item.code === locale ? ' aria-current="true"' : ""}><bdi dir="${item.dir}">${escape(item.name)}</bdi></a></li>`)}
    </ul>
  </details>`;
}

function SiteHeader({ locale, docsUrl, languagePicker }: {
  locale: LocaleCode;
  docsUrl?: (path: string) => string;
  languagePicker?: ReturnType<typeof template>;
}) {
  const t = messages[locale];
  const prefix = localePrefix(locale);
  const home = "/" + prefix;
  const docs = docsUrl ? docsUrl("index.html") : hostedDocsUrl(prefix);
  const search = docsUrl ? docsUrl("search.html") : hostedDocsUrl(prefix + "search.html");
  return template`<header class="site-header">
    ${docsUrl ? template`<button id="nav-toggle" type="button" aria-label="${attr(t.navToggle)}"
      aria-controls="sidebar" aria-expanded="false" hidden>${sidebarIcon}</button>` : ""}
    <a class="site-brand" href="${attr(home)}" aria-label="Shrimply"${docsUrl ? "" : ' aria-current="page"'}>
      ${appIcon}<span class="brand-label">Shrimply</span>
    </a>
    <nav aria-label="${attr(t.mainNav)}">
      <a href="${attr(docs)}" aria-label="${attr(t.docs)}"${docsUrl ? ' aria-current="true"' : ""}>${docsIcon}<span>${escape(t.docs)}</span></a>
      <a href="${repository}" aria-label="GitHub">${sourceIcon}<span>GitHub</span></a>
    </nav>
    <button id="search-toggle" type="button" aria-label="${attr(t.searchDocs)}"
      aria-controls="header-search" aria-expanded="false" hidden>${magnifier}</button>
    <form class="header-search" id="header-search" action="${attr(search)}" role="search">
      ${magnifier}
      <input type="search" name="q" aria-label="${attr(t.searchDocs)}" placeholder="${attr(t.searchPlaceholder)}" enterkeyhint="search" required>
    </form>
    ${languagePicker ?? ""}
  </header>`;
}

type DocumentProps = {
  locale: LocaleCode;
  title: string;
  assetUrl?: (path: string) => string;
  head: ReturnType<typeof template>;
  children: ReturnType<typeof template>;
};

function SiteDocument({ locale, title, assetUrl = hostedDocsUrl, head, children }: DocumentProps) {
  const info = localeInfo(locale);
  return template`<html lang="${locale}" dir="${info.dir}"${locale === defaultLocale ? "" : ` data-locale="${locale}"`}>
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${escape(title)}</title>
  <link rel="icon" href="${attr(assetUrl("_static/shrimply-symbolic.svg"))}" type="image/svg+xml">
  <link rel="preconnect" href="https://fonts.googleapis.com">
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
  <link rel="stylesheet" href="${attr(webfontStylesheet(locale))}">
  <link rel="stylesheet" href="${attr(assetUrl("_static/docs.css"))}">
  ${head}
</head>
<body>${children}</body>
</html>`;
}

function alternateLinks(pathFor: (code: LocaleCode) => string) {
  return template`${locales.map(({ code }) => template`
  <link rel="alternate" hreflang="${code}" href="${attr(origin + pathFor(code))}">`)}
  <link rel="alternate" hreflang="x-default" href="${attr(origin + pathFor(defaultLocale))}">`;
}

function formatInlineTemplate(pattern: string, replacements: Record<string, ReturnType<typeof template>>) {
  return pattern.split(/(\{[a-z]+\})/g).map((part) => {
    const key = part.match(/^\{([a-z]+)\}$/)?.[1];
    return key && key in replacements ? replacements[key] : escape(part);
  });
}

type Installation = { flatpak: string; homebrew: string; powershell: string; obtainium: string };

function installCommand(command: string, language = "bash") {
  return template`<pre><code class="language-${language}">${ssr(highlightCode(command, language))}</code></pre>`;
}

function Landing({ locale, flatpak, homebrew, powershell, obtainium }: Installation & { locale: LocaleCode }) {
  const t = messages[locale];
  const prefix = localePrefix(locale);
  const docs = (path: string) => hostedDocsUrl(prefix + path);
  const localeUrl = (code: LocaleCode) => "/" + localePrefix(code);
  const androidSteps = formatInlineTemplate(t.landing.androidInstall, {
    obtainium: template`<a href="https://obtainium.imranr.dev">Obtainium</a>`,
    add: template`<a href="${attr(obtainium)}">${escape(t.landing.androidAdd)}</a>`,
  });
  const platforms = [
    { id: "linux", name: "Linux", steps: installCommand(flatpak) },
    { id: "macos", name: "macOS", steps: installCommand(homebrew) },
    { id: "windows", name: "Windows", steps: installCommand(powershell, "powershell") },
    { id: "android", name: "Android", steps: template`<p>${androidSteps}</p>` },
    { id: "ios", name: "iOS", steps: template`<p>${escape(t.landing.comingSoon)}</p>` },
  ];
  return createComponent(SiteDocument, {
    locale,
    title: "Shrimply",
    head: template`<meta name="description" content="${attr(t.landing.description)}">${alternateLinks(localeUrl)}
      <script defer src="${hostedDocsUrl("_static/install.js")}"></script>`,
    children: template`${createComponent(SiteHeader, {
      locale,
      languagePicker: createComponent(LanguagePicker, { locale, localeUrl, label: t.language }),
    })}
  <main class="landing">
    <section class="landing-hero" aria-labelledby="landing-title">
      <div class="hero-intro">
        <div class="hero-heading">
          <img class="hero-icon" src="${hostedDocsUrl("_static/shrimply.svg")}" width="128" height="128" alt="">
          <h1 id="landing-title">Shrimply <span>${escape(t.landing.tagline)}</span></h1>
        </div>
        <p>${escape(t.landing.description)}</p>
        <div class="hero-actions">
          <a class="action-link primary" href="#install">${installIcon}${escape(t.landing.install)}</a>
          <a class="action-link" href="${attr(docs(""))}">${docsIcon}${escape(t.landing.documentation)}</a>
        </div>
      </div>
      <div class="hero-preview">
        <img class="landing-screenshot" src="${hostedDocsUrl("img/editor-overview.png")}" width="1150" height="791"
          alt="${attr(t.landing.screenshotAlt)}">
      </div>
    </section>
    <section class="landing-install" id="install" aria-labelledby="install-title">
      <h2 id="install-title">${escape(t.landing.installHeading)}</h2>
      <p>${escape(t.landing.preAlpha)}</p>
      <fieldset class="installation" aria-label="${attr(t.landing.installPlatform)}">
        ${platforms.map(({ id, name, steps }) => template`
          <input type="radio" name="install-platform" id="install-${id}" aria-controls="install-${id}-instructions"${id === "linux" ? " checked" : ""}>
          <label for="install-${id}" id="install-${id}-label">${name}</label>
          <section class="install-panel" id="install-${id}-instructions" aria-labelledby="install-${id}-label">
            ${steps}
            ${id === "ios" ? "" : template`<a href="${attr(docs("editor/" + id + ".html"))}">${escape(t.landing.platformGuide.replace("{platform}", name))}</a>`}
          </section>`)}
      </fieldset>
    </section>
    <nav class="landing-links" aria-label="${attr(t.landing.projectLinks)}">
      <a class="landing-card" href="${repository}">${escape(t.landing.viewSource)}${sourceIcon}</a>
      <a class="landing-card" href="${discussion}">${escape(t.landing.discussion)}${discussionIcon}</a>
    </nav>
  </main>
  <footer class="landing-footer">
    <nav aria-label="${attr(t.landing.footerNav)}">
      <section>
        <h2>${escape(t.landing.documentation)}</h2>
        <ul>
          <li><a href="${attr(docs(""))}">${escape(t.landing.overview)}</a></li>
          <li><a href="${attr(docs("ebi/quickstart.html"))}">Ebi</a></li>
        </ul>
      </section>
      <section>
        <h2>${escape(t.landing.community)}</h2>
        <ul><li><a href="${discussion}">${escape(t.landing.discussion)}</a></li></ul>
      </section>
      <section>
        <h2>${escape(t.landing.project)}</h2>
        <ul>
          <li><a href="${repository}">GitHub</a></li>
          <li><a href="${attr(docs("licenses.html"))}">${escape(t.landing.licenses)}</a></li>
        </ul>
      </section>
    </nav>
  </footer>`,
  });
}

function Layout({ locale, id, title, html, headings, pages, searchIndex, previous, next }: Page) {
  const t = messages[locale];
  const home = id === "index";
  const search = id === "search";
  const prefix = localePrefix(locale);
  const pageDir = posix.dirname(prefix + id);
  const assetUrl = (path: string) => posix.relative(pageDir, path);
  const docsUrl = (path: string) => posix.relative(posix.dirname(id), path);
  const pageUrl = (page: string) => attr(docsUrl(page + ".html"));
  const localeUrl = (code: LocaleCode) => posix.relative(pageDir, localePrefix(code) + id + ".html");
  const editUrl = locale === defaultLocale
    ? `${repository}/edit/main/docs/source/${encodeURI(id)}.md`
    : `${repository}/edit/main/docs/locales/${locale}/${encodeURI(id)}.md`;
  const pageTitle = (page: string) => escape(page === "index" ? t.home : pages.get(page)!.title);
  const link = (page: string) => {
    const label = page.endsWith("/install") ? escape(t.installation)
      : page.endsWith("/development") ? escape(t.development)
      : pageTitle(page);
    return template`<a href="${pageUrl(page)}"${id === page ? ' aria-current="page"' : ""}>${label}</a>`;
  };
  const pager = (rel: string, page: string, label: string) => template`
    <a rel="${rel}" href="${pageUrl(page)}">
      ${chevron}<span><small>${escape(label)}</small>${pageTitle(page)}</span>
    </a>`;

  function navItem(page: string): ReturnType<typeof template> {
    const subpages = children[page];
    return subpages ? template`<li class="branch">
      ${link(page)}
      <details${pageTree(page).includes(id) ? " open" : ""}>
        <summary aria-label="${attr(t.subpagesOf.replace("{title}", pages.get(page)!.title))}">${chevron}</summary>
        <ul>${subpages.map(navItem)}</ul>
      </details>
    </li>` : template`<li>${link(page)}</li>`;
  }

  const navigation = sections.map((section) => template`
    <p class="nav-caption">${escape(t.sections[section.key])}</p>
    <ul>${section.pages.map(navItem)}</ul>`);

  const alternates = search ? "" : alternateLinks(
    (code) => "/docs/" + localePrefix(code) + (home ? "" : id + ".html"),
  );

  return createComponent(SiteDocument, {
    locale,
    title: home ? t.docsTitle : title + " · " + t.docsTitle,
    assetUrl,
    head: template`<meta property="og:title" content="${attr(title)}">
  <meta property="og:site_name" content="${attr(t.docsTitle)}">
  <meta property="og:image" content="${origin}/docs/_static/shrimply.svg">${alternates}
  <link rel="stylesheet" href="${attr(assetUrl("_ebi/playground.css"))}">
  <script defer src="${attr(assetUrl("_static/browser.js"))}"></script>`,
    children: template`<a class="skip-link" href="#main">${escape(t.skipToContent)}</a>
  <div class="site">
    ${createComponent(SiteHeader, { locale, docsUrl })}
    <aside class="sidebar" id="sidebar">
      <div class="sidebar-content">
        <nav class="site-nav" aria-label="${attr(t.documentationNav)}">${navigation}</nav>
      </div>
    </aside>
    <div class="sidebar-scrim" aria-hidden="true"></div>
    <div id="page-content">
    <div class="toolbar">
      ${createComponent(LanguagePicker, { locale, localeUrl, label: t.language })}
      ${search ? "" : template`<a class="edit-link" rel="edit" href="${attr(editUrl)}"
        aria-label="${attr(t.editPage)}" title="${attr(t.editPage)}">${pencil}</a>`}
    </div>
    ${!home && headings.length ? template`<aside class="toc">
      <details open>
        <summary>${escape(t.onThisPage)}${chevron}</summary>
        <nav aria-label="${attr(t.onThisPage)}">
          <ul>${headings.map(({ id, title, level }) => template`<li data-level="${level}"><a href="#${attr(encodeURIComponent(id))}">${escape(title)}</a></li>`)}</ul>
        </nav>
      </details>
    </aside>` : ""}
    <main id="main" tabindex="-1" data-page="${attr(id)}">
      ${search ? template`<h1>${escape(t.searchTitle)}</h1>
        <p id="search-status" role="status"
          data-one="${attr(t.searchOne)}"
          data-many="${attr(t.searchMany)}"
          data-empty="${attr(t.searchEmpty)}"
          data-unavailable="${attr(t.searchUnavailable)}"></p>
        <ol id="search-results"></ol>
        <script type="application/json" id="search-index">${searchIndex}</script>` : ssr(html!)}
      ${previous || next ? template`<nav class="related" aria-label="${attr(t.adjacentPages)}">
        ${previous ? pager("prev", previous, t.previous) : ""}
        ${next ? pager("next", next, t.next) : ""}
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

export function renderLanding(installation: Installation & { locale: LocaleCode }) {
  return render(() => createComponent(Landing, installation));
}
