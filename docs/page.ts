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
  hi: "Noto+Sans+Devanagari:wght@400..800",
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
const [
  chevron, magnifier, pencil, appIcon, sidebarIcon, sourceIcon, installIcon, docsIcon, discussionIcon, translateIcon,
  openIcon, ebiIcon, integrationsIcon, importIcon, collabIcon, computeIcon, rawIcon, playIcon,
] = await Promise.all([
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
  icon(iconDevelopmentKit + "heart.svg"),
  icon(iconDevelopmentKit + "magic-wand.svg"),
  icon(iconDevelopmentKit + "cubes.svg"),
  icon(iconDevelopmentKit + "import.svg"),
  icon(iconDevelopmentKit + "people.svg"),
  icon(iconDevelopmentKit + "ai-slop.svg"),
  icon(iconDevelopmentKit + "camera-shutter.svg"),
  icon(adwaita + "actions/media-playback-start-symbolic.svg"),
]);

const fossVennArt = ssr(`<svg class="bento-open-art" aria-hidden="true" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 360 184" preserveAspectRatio="xMidYMid meet"><defs><pattern id="foss-hatch" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="5" height="5" fill="#57e389"/><line x1="0" y1="0" x2="0" y2="5" stroke="#26a269" stroke-opacity=".35" stroke-width="2"/></pattern><pattern id="foss-dots" width="5.5" height="5.5" patternUnits="userSpaceOnUse"><rect width="5.5" height="5.5" fill="#f8e45c"/><circle cx="2.75" cy="2.75" r="1.2" fill="#e5a50a" fill-opacity=".55"/></pattern></defs><rect x="-600" y="-200" width="780" height="584" fill="url(#foss-hatch)"/><rect x="180" y="-200" width="780" height="584" fill="url(#foss-dots)"/><circle cx="180" cy="92" r="104" fill="#18181c"/><g fill="#ffffff" font-family="var(--font-mono)" font-size="17" font-weight="900"><text x="0" y="0" transform="translate(114.23 60.33) rotate(-64.29)" text-anchor="middle" dominant-baseline="central">F</text><text x="0" y="0" transform="translate(122.93 46.49) rotate(-51.43)" text-anchor="middle" dominant-baseline="central">R</text><text x="0" y="0" transform="translate(134.49 34.93) rotate(-38.57)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(148.33 26.23) rotate(-25.71)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(180.00 19.00) rotate(0.00)" text-anchor="middle" dominant-baseline="central">&amp;</text><text x="0" y="0" transform="translate(211.67 26.23) rotate(25.71)" text-anchor="middle" dominant-baseline="central">O</text><text x="0" y="0" transform="translate(225.51 34.93) rotate(38.57)" text-anchor="middle" dominant-baseline="central">P</text><text x="0" y="0" transform="translate(237.07 46.49) rotate(51.43)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(245.77 60.33) rotate(64.29)" text-anchor="middle" dominant-baseline="central">N</text><text x="0" y="0" fill-opacity=".45" transform="translate(253.00 92.00) rotate(90.00)" text-anchor="middle" dominant-baseline="central">·</text><text x="0" y="0" transform="translate(245.77 123.67) rotate(115.71)" text-anchor="middle" dominant-baseline="central">F</text><text x="0" y="0" transform="translate(237.07 137.51) rotate(128.57)" text-anchor="middle" dominant-baseline="central">R</text><text x="0" y="0" transform="translate(225.51 149.07) rotate(141.43)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(211.67 157.77) rotate(154.29)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(180.00 165.00) rotate(180.00)" text-anchor="middle" dominant-baseline="central">&amp;</text><text x="0" y="0" transform="translate(148.33 157.77) rotate(205.71)" text-anchor="middle" dominant-baseline="central">O</text><text x="0" y="0" transform="translate(134.49 149.07) rotate(218.57)" text-anchor="middle" dominant-baseline="central">P</text><text x="0" y="0" transform="translate(122.93 137.51) rotate(231.43)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(114.23 123.67) rotate(244.29)" text-anchor="middle" dominant-baseline="central">N</text><text x="0" y="0" fill-opacity=".45" transform="translate(107.00 92.00) rotate(270.00)" text-anchor="middle" dominant-baseline="central">·</text></g><path d="M12 18H78C99 18 116 37 116 60C116 83 100 102 80 102C91 102 99 92 99 81C99 69 91 61 80 61H48C28 61 12 42 12 18Z M12 77L80 102H34C21 102 12 92 12 77Z M48 77H59C71 77 80 88 80 102Z M38 34A4.5 4.5 0 1 0 29 34A4.5 4.5 0 1 0 38 34Z" fill="#ffa348" fill-rule="evenodd" transform="translate(180 92) scale(.54) translate(-64 -60)"/></svg>`);

function installCommand(command: string, language = "bash") {
  return template`<pre><code class="language-${language}">${ssr(highlightCode(command, language))}</code></pre>`;
}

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


type BentoCardProps = {
  id: string;
  icon: ReturnType<typeof ssr>;
  title: string;
  body: string;
  visual?: ReturnType<typeof template>;
  links: { href: string; label: string }[];
  background?: ReturnType<typeof template>;
};

function BentoCard({ id, icon: cardIcon, title, body, visual, links, background }: BentoCardProps) {
  return template`<article class="bento-card bento-${id}">
      ${background ?? ""}
      <div class="bento-copy">
        <div class="bento-head">
          <span class="bento-icon">${cardIcon}</span>
          <h2>${escape(title)}</h2>
        </div>
        <p class="bento-body">${escape(body)}</p>
      </div>
      ${visual ? template`<div class="bento-visual">${visual}</div>` : ""}
      <div class="bento-links">
        ${links.map(({ href, label }) => template`<a class="bento-link" href="${attr(href)}"><span>${escape(label)}</span>${chevron}</a>`)}
      </div>
    </article>`;
}

const importFormats = [
  { name: "Premiere Pro", ext: ".prproj" },
  { name: "Final Cut Pro", ext: ".fcpxml" },
  { name: "DaVinci Resolve", ext: ".drp · .drt" },
  { name: "Kdenlive", ext: ".kdenlive" },
  { name: "OpenTimelineIO", ext: ".otio" },
];

function Landing({ locale, flatpak, homebrew, powershell, obtainium }: Installation & { locale: LocaleCode }) {
  const t = messages[locale];
  const prefix = localePrefix(locale);
  const docs = (path: string) => hostedDocsUrl(prefix + path);
  const localeUrl = (code: LocaleCode) => "/" + localePrefix(code);
  const androidSteps = formatInlineTemplate(t.landing.androidInstall, {
    obtainium: template`<a href="https://obtainium.imranr.dev">Obtainium</a>`,
    add: template`<a href="${attr(obtainium)}">${escape(t.landing.androidAdd)}</a>`,
  });
  const platforms: { id: string; name: string; steps: ReturnType<typeof template>; guide?: string; guideLabel?: string }[] = [
    { id: "linux", name: "Linux", steps: installCommand(flatpak) },
    { id: "macos", name: "macOS", steps: installCommand(homebrew) },
    { id: "windows", name: "Windows", steps: installCommand(powershell, "powershell") },
    { id: "android", name: "Android", steps: template`<p>${androidSteps}</p>` },
    { id: "ios", name: "iOS", steps: template`<p>${escape(t.landing.iosContribute)}</p>`, guide: docs("contributing.html"), guideLabel: t.landing.contributing },
  ];
  const bentoCards: BentoCardProps[] = [
    {
      id: "open",
      icon: openIcon,
      title: t.landing.openTitle,
      body: t.landing.openBody,
      visual: template`<div class="bento-open-stage" aria-hidden="true">${fossVennArt}</div>`,
      links: [
        { href: repository, label: "GitHub" },
        { href: docs("licenses.html"), label: t.landing.licenses },
      ],
    },
    {
      id: "ebi",
      icon: ebiIcon,
      title: t.landing.ebiTitle,
      body: t.landing.ebiBody,
      visual: template`<div class="bento-ebi-stage" aria-hidden="true"><span class="bento-ebi-shape"></span></div>`,
      links: [{ href: docs("ebi/quickstart.html"), label: t.landing.ebiLink }],
    },
    {
      id: "collab",
      icon: collabIcon,
      title: t.landing.collabTitle,
      body: t.landing.collabBody,
      visual: template`<div class="bento-timeline" aria-hidden="true" dir="ltr">
          <div class="bento-ruler">
            <span>0:20</span><span>0:40</span><span>1:00</span><span>1:20</span>
          </div>
          <div class="bento-tracks">
            <div class="bento-track caption-track">
              <span class="bento-track-label caption">S0</span>
              <div class="bento-lane">
                <span class="bento-clip caption" style="--start: 3%; --width: 24%;"></span>
                <span class="bento-clip caption" style="--start: 30%; --width: 28%;"></span>
                <span class="bento-clip caption" style="--start: 62%; --width: 24%;"></span>
              </div>
            </div>
            <div class="bento-track">
              <span class="bento-track-label video">V0</span>
              <div class="bento-lane">
                <span class="bento-clip video" style="--start: 2%; --width: 19%;"></span>
                <span class="bento-clip video peer-moved-clip"></span>
                <span class="bento-clip video" style="--start: 78%; --width: 19%;"></span>
              </div>
            </div>
            <div class="bento-track">
              <span class="bento-track-label audio">A0</span>
              <div class="bento-lane">
                <span class="bento-clip audio" style="--start: 4%; --width: 38%;"></span>
                <span class="bento-clip audio" style="--start: 46%; --width: 44%;"></span>
              </div>
            </div>
            <span class="bento-peer peer-a"><span class="bento-peer-tag">maya</span></span>
            <span class="bento-peer peer-b"><span class="bento-peer-tag">${playIcon}<span>kai</span></span></span>
            <span class="bento-playhead"></span>
          </div>
        </div>`,
      links: [{ href: docs("project-server/index.html"), label: t.sections.projectServer }],
    },
    {
      id: "raw",
      icon: rawIcon,
      title: t.landing.rawTitle,
      body: t.landing.rawBody,
      background: template`<video class="bento-bg-video" autoplay muted loop playsinline aria-hidden="true" poster="${hostedDocsUrl("img/flower-poster.jpg")}">
          <source src="${hostedDocsUrl("img/flower.webm")}" type="video/webm">
          <source src="${hostedDocsUrl("img/flower.mp4")}" type="video/mp4">
        </video>`,
      visual: template`<div class="bento-raw-formats">
          <div class="bento-raw-badge"><strong dir="ltr">R3D</strong><span>RED</span></div>
          <div class="bento-raw-badge"><strong dir="ltr">BRAW</strong><span>Blackmagic</span></div>
          <div class="bento-raw-badge"><strong dir="ltr">ProRes</strong><span>Apple</span></div>
        </div>`,
      links: [{ href: docs("editor/integrations/nonfree-codecs.html"), label: t.landing.rawLink }],
    },
    {
      id: "integrations",
      icon: integrationsIcon,
      title: t.landing.integrationsTitle,
      body: t.landing.integrationsBody,
      visual: template`<div class="bento-integrations-stage" aria-hidden="true">
          <div class="bento-icon-cluster">
            <img class="cluster-icon cluster-shrimply" src="${hostedDocsUrl("_static/shrimply.svg")}" width="128" height="128" alt="">
            <img class="cluster-icon cluster-krita" src="${hostedDocsUrl("img/icon-krita.svg")}" width="128" height="128" alt="">
            <img class="cluster-icon cluster-psd" src="${hostedDocsUrl("img/icon-photoshop.svg")}" width="128" height="125" alt="">
            <img class="cluster-icon cluster-blender" src="${hostedDocsUrl("img/icon-blender.svg")}" width="128" height="103" alt="">
            <span class="cluster-icon cluster-manim"><img src="${hostedDocsUrl("img/icon-manim.svg")}" width="128" height="88" alt=""></span>
          </div>
        </div>`,
      links: [{ href: docs("editor/integrations.html"), label: t.landing.integrationsLink }],
    },
    {
      id: "import",
      icon: importIcon,
      title: t.landing.importTitle,
      body: t.landing.importBody,
      visual: template`<ul class="bento-pills">
          ${importFormats.map(({ name, ext }) => template`<li><span>${escape(name)}</span><code dir="ltr">${escape(ext)}</code></li>`)}
        </ul>`,
      links: [{ href: docs("editor/import.html"), label: t.landing.importLink }],
    },
    {
      id: "ai",
      icon: computeIcon,
      title: t.landing.aiTitle,
      body: t.landing.aiBody,
      visual: template`<ul class="bento-pillars">
          <li>
            <strong>Compute Server</strong>
            <span>${escape(t.landing.aiSelfHosted)}</span>
            <code dir="ltr">Parakeet · Qwen3 · SAM 2.1 · Wan 2.2 · COLMAP</code>
          </li>
          <li>
            <strong>Google Vertex AI</strong>
            <span>${escape(t.landing.aiVertex)}</span>
            <code dir="ltr">Veo · Lyria</code>
          </li>
          <li>
            <strong>GitHub Copilot</strong>
            <span>${escape(t.landing.aiCopilot)}</span>
            <code dir="ltr">Ebi · Expressions</code>
          </li>
        </ul>`,
      links: [
        { href: docs("compute-server/index.html"), label: t.sections.computeServer },
        { href: docs("editor/integrations/copilot.html"), label: "GitHub Copilot" },
      ],
    },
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
        ${platforms.map(({ id, name, steps, guide = docs("editor/" + id + ".html"), guideLabel = t.landing.platformGuide.replace("{platform}", name) }) => template`
          <input type="radio" name="install-platform" id="install-${id}" aria-controls="install-${id}-instructions"${id === "linux" ? " checked" : ""}>
          <label for="install-${id}" id="install-${id}-label">${name}</label>
          <section class="install-panel" id="install-${id}-instructions" aria-labelledby="install-${id}-label">
            ${steps}
            <a href="${attr(guide)}">${escape(guideLabel)}</a>
          </section>`)}
      </fieldset>
    </section>
    <section class="landing-bento">
      <div class="bento-grid">
        ${bentoCards.map((card) => createComponent(BentoCard, card))}
      </div>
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
