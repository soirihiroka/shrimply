import { build as viteBuild } from "vite";
import { existsSync } from "node:fs";
import { rm } from "node:fs/promises";
import { basename, posix, resolve, sep } from "node:path";
import { playgroundMarkup, type PlaygroundMode } from "../editor/crates/ebi/web/playground-markup";
import { rawStudioTemplates, type StudioTemplate } from "./ebi-studio-templates";
import { ebiCodeTools, offline, packages, playground } from "./ebi-web";
import { highlightCode } from "./highlight";
import { defaultLocale, ebiMessages, localePrefix, locales, messages, type LocaleCode } from "./locales";
import { pageTree, sections } from "./navigation";
import { origin, renderEbiStudio, renderLanding, renderPage, type Heading } from "./page";

export const source = import.meta.dir + "/source";
export const localesDir = import.meta.dir + "/locales";
export const ebiWeb = resolve(import.meta.dir, "../editor/crates/ebi/web");
const output = import.meta.dir + "/build";
const site = "https://docs.invalid";

const runtimePaths: Record<string, string> = {};
if (import.meta.main) {
  for (const files of packages) {
    const hash = new Bun.CryptoHasher("sha256");
    for (const file of files) hash.update(await Bun.file(playground + "/pkg/" + file).bytes());
    const version = hash.digest("hex").slice(0, 16);
    for (const file of files) runtimePaths[file] = version + "/" + file;
  }
}

const headingOptions = { headings: { ids: true, autolink: false } };
const adwaita = resolve(import.meta.dir, "../external/adwaita-icon-theme/Adwaita/symbolic");
const iconRoots = [resolve(import.meta.dir, "../assets/icons") + sep, adwaita + sep];
const iconLicenses = new Map(["Fluent-LICENSE", "Material-LICENSE"].map((file) => [
  "_ebi/" + file, resolve(import.meta.dir, "../editor/crates/ika-icons/catalogs", file),
]));
const playgroundModes = new Map<string, PlaygroundMode>([
  ["ebi-demo", "expression"],
  ["ebi-demo-open", "animation"],
  ["ebi-scene", "animation"],
]);

type RenderedPage = {
  id: string;
  title: string;
  allHeadings: Heading[];
  headings: Heading[];
  searchText: string;
  ids: Set<string>;
  links: URL[];
  html: string;
  installCommands?: string;
  obtainium?: string;
};

export async function renderSite() {
  const sourceFiles = new Set(Array.from(new Bun.Glob("**/*").scanSync(source), (file) => file.replaceAll(sep, "/")));
  const assets = new Set([...sourceFiles].filter((file) => /^(?:_static|img)\//.test(file)));
  const icons = new Map<string, string>();
  const errors: string[] = [];
  const order = ["index", ...sections.flatMap(({ pages }) => pages.flatMap(pageTree))];
  const ordered = new Set(order);
  if (ordered.size !== order.length) errors.push("Navigation lists a page more than once");

  const formattedCache = new Map<string, string>();
  const highlightedCache = new Map<string, string>();

  function formatEbi(code: string) {
    let formatted = formattedCache.get(code);
    if (formatted === undefined) {
      formatted = ebiCodeTools.format_source(code);
      formattedCache.set(code, formatted);
    }
    return formatted;
  }

  function highlightCached(code: string, language: string) {
    const key = language + "\0" + code;
    let html = highlightedCache.get(key);
    if (html === undefined) {
      html = highlightCode(code, language);
      highlightedCache.set(key, html);
    }
    return html;
  }

  async function renderLocalePages(
    locale: LocaleCode,
    englishPages?: ReadonlyMap<string, RenderedPage>,
  ): Promise<Map<string, RenderedPage>> {
    const isDefault = locale === defaultLocale;
    const prefix = localePrefix(locale);
    const rootDir = isDefault ? source : localesDir + "/" + locale;
    const labelPrefix = isDefault ? "" : `[${locale}] `;
    if (!existsSync(rootDir)) {
      errors.push(`Missing locale directory ${rootDir}`);
      return new Map();
    }

    const mdFiles = new Set(Array.from(new Bun.Glob("**/*.md").scanSync(rootDir), (file) => file.replaceAll(sep, "/")));
    const pages = new Map(await Promise.all(
      [...mdFiles].sort().map(async (file) => {
        const id = file.slice(0, -3);
        const pageDir = posix.dirname(prefix + id);
        const markdown = await Bun.file(rootDir + "/" + file).text();
        const rawHeadings: Heading[] = [];
        const codeBlocks: { code: string; language: string }[] = [];
        let installCommands: string | undefined;
        let obtainium: string | undefined;

        const searchText = Bun.markdown.render(markdown, {
          heading(title, { id: headingId, level }) {
            rawHeadings.push({ id: headingId ?? "", title, level });
            return title + "\n";
          },
          paragraph: (text) => text + "\n",
          listItem: (text) => text + "\n",
          tr: (text) => text + "\n",
          td: (text) => text + " ",
          th: (text) => text + " ",
          code(text, info) {
            if (isDefault && !installCommands && info?.language === "console" && (id === "editor/linux" || id === "editor/macos")) {
              const commands = text.match(/^\$ (?:flatpak|brew) install .+$/gm);
              installCommands = commands?.map((command) => command.slice(2)).join("\n");
            }
            if (isDefault && !installCommands && id === "editor/windows" && info?.language === "powershell") {
              installCommands = text.trim().match(/^irm https:\/\/\S+ \| iex$/)?.[0];
            }
            codeBlocks.push({ code: text, language: info?.language?.toLowerCase() ?? "" });
            return text + "\n";
          },
          html: () => "",
        }, headingOptions).replace(/\s+/g, " ").trim();

        const title = rawHeadings[0];
        if (title?.level !== 1 || rawHeadings.slice(1).some(({ level }) => level === 1)) {
          throw new Error(labelPrefix + file + " must have exactly one level-one heading");
        }

        const english = englishPages?.get(id);
        let allHeadings = rawHeadings;
        if (english) {
          if (rawHeadings.length !== english.allHeadings.length ||
              rawHeadings.some((heading, index) => heading.level !== english.allHeadings[index].level)) {
            errors.push(
              `${labelPrefix}${file} headings (${rawHeadings.map((h) => "h" + h.level).join(",")}) ` +
              `do not match English (${english.allHeadings.map((h) => "h" + h.level).join(",")})`,
            );
          }
          allHeadings = rawHeadings.map((heading, index) => ({
            ...heading,
            id: english.allHeadings[index]?.id ?? (heading.id || `section-${index}`),
          }));
        }

        const headings = allHeadings.slice(1).filter((heading) => heading.id);
        const ids = new Set<string>();
        const links: URL[] = [];
        const base = new URL(file, site);
        let codeIndex = 0;
        let headingIndex = 0;
        let animationCount = 0;

        const rewriter = new HTMLRewriter();
        if (!isDefault) {
          rewriter.on("h1, h2, h3, h4, h5, h6", {
            element(element) {
              const heading = allHeadings[headingIndex++];
              if (heading?.id) element.setAttribute("id", heading.id);
            },
          });
        }
        const html = rewriter
          .on("pre", {
            async element(element) {
              const block = codeBlocks[codeIndex++];
              if (!block) throw new Error(labelPrefix + file + " contains code outside a Markdown fence");
              const { language } = block;
              if (!language || language === "text" || language === "plain") return;
              const mode = playgroundModes.get(language);
              let code = block.code;
              let highlighted: string;
              try {
                if (language === "ebi-scene") {
                  const scene = posix.normalize(posix.join(posix.dirname(file), code.trim()));
                  if (!scene.startsWith("ebi/scenes/") || !scene.endsWith(".ebi") || !sourceFiles.has(scene)) {
                    throw new Error("Unknown Ebi scene " + scene);
                  }
                  assets.add(scene);
                  code = await Bun.file(source + "/" + scene).text();
                }
                if (mode || language === "ebi") code = formatEbi(code);
                highlighted = highlightCached(code, mode ? "ebi" : language);
              } catch (cause) {
                throw new Error(`Could not render ${language} code block ${codeIndex} in ${labelPrefix}${file}`, { cause });
              }
              if (mode) {
                const active = mode !== "animation" || animationCount++ === 0;
                const widget = playgroundMarkup(code, mode, { highlighted, active, table: ebiMessages[locale] });
                element.replace(`<div class="ebi-widget">${widget}</div>`, { html: true });
              } else {
                element.setInnerContent(`<code class="language-${Bun.escapeHTML(language)}">${highlighted}</code>`, { html: true });
              }
            },
          })
          .on("table", {
            element(element) {
              element.before('<div class="table-scroll column-view" tabindex="0">', { html: true });
              element.after("</div>", { html: true });
            },
          })
          .on("[id]", {
            element(element) {
              const elementId = element.getAttribute("id")!;
              if (ids.has(elementId)) errors.push(labelPrefix + file + " has duplicate anchor #" + elementId);
              ids.add(elementId);
            },
          })
          .on("a[href]", {
            element(element) {
              const href = element.getAttribute("href")!;
              const url = new URL(href, base);
              if (isDefault && !obtainium && id === "editor/android" && url.hostname === "apps.obtainium.imranr.dev") obtainium = url.href;
              if (url.origin !== site) return;
              links.push(url);
              const path = href.split(/[?#]/, 1)[0];
              if (path.endsWith(".md")) {
                element.setAttribute("href", path.slice(0, -3) + ".html" + href.slice(path.length));
              } else if (!isDefault && path) {
                const target = decodeURIComponent(url.pathname.slice(1));
                if (assets.has(target) || iconLicenses.has(target)) {
                  element.setAttribute("href", posix.relative(pageDir, target) + url.search + url.hash);
                }
              }
            },
          })
          .on("img[src]", {
            async element(element) {
              const src = element.getAttribute("src")!;
              const url = new URL(src, base);
              if (url.origin !== site) return;
              const resolved = resolve(source, posix.dirname(file), decodeURIComponent(src.split(/[?#]/)[0]));
              if (!iconRoots.some((root) => resolved.startsWith(root))) {
                links.push(url);
                if (!isDefault) {
                  const target = decodeURIComponent(url.pathname.slice(1));
                  element.setAttribute("src", posix.relative(pageDir, target) + url.search + url.hash);
                }
                return;
              }

              const name = basename(resolved);
              if (!await Bun.file(resolved).exists()) {
                errors.push(labelPrefix + file + " references missing icon " + src);
              } else if (icons.has(name) && icons.get(name) !== resolved) {
                errors.push(labelPrefix + file + " references an icon with a duplicate filename " + name);
              } else {
                icons.set(name, resolved);
                element.setAttribute("src", posix.relative(pageDir, "_images/" + name));
              }
            },
          })
          .transform(new Response(Bun.markdown.html(markdown, headingOptions)));

        const rendered = await html.text();
        if (codeIndex !== codeBlocks.length) throw new Error(labelPrefix + file + " contains an unprocessed code fence");
        return [id, {
          id, title: title.title, allHeadings, headings, searchText, ids, links, html: rendered, installCommands, obtainium,
        }] as const;
      }),
    ));

    for (const page of pages.values()) {
      for (const url of page.links) {
        const path = decodeURIComponent(url.pathname.slice(1)) || "index.md";
        const file = path.replace(/\.html$/, ".md");
        if (file.endsWith(".md") ? !mdFiles.has(file) : !assets.has(file) && !iconLicenses.has(file)) {
          errors.push(labelPrefix + page.id + ".md links to missing file " + path);
        } else if (url.hash && file.endsWith(".md")) {
          const anchor = decodeURIComponent(url.hash.slice(1));
          if (!pages.get(file.slice(0, -3))?.ids.has(anchor)) {
            errors.push(labelPrefix + page.id + ".md links to missing anchor " + path + url.hash);
          }
        }
      }
    }

    for (const id of order) {
      if (!pages.has(id)) errors.push(labelPrefix + "Navigation lists missing page " + id);
    }
    for (const id of pages.keys()) {
      if (!ordered.has(id)) errors.push(labelPrefix + "Navigation omits " + id);
    }

    return pages;
  }

  const englishPages = await renderLocalePages(defaultLocale);

  const localePages = new Map<LocaleCode, Map<string, RenderedPage>>([[defaultLocale, englishPages]]);
  for (const { code } of locales) {
    if (code === defaultLocale) continue;
    localePages.set(code, await renderLocalePages(code, englishPages));
  }
  if (errors.length) throw new Error(errors.join("\n"));

  const flatpak = englishPages.get("editor/linux")?.installCommands;
  const homebrew = englishPages.get("editor/macos")?.installCommands;
  const powershell = englishPages.get("editor/windows")?.installCommands;
  const obtainium = englishPages.get("editor/android")?.obtainium;
  if (!flatpak || !homebrew || !powershell || !obtainium) throw new Error("Missing homepage installation instructions in the platform guides");

  const studioTemplates: Record<string, StudioTemplate> = Object.fromEntries(
    Object.entries(rawStudioTemplates).map(([id, tpl]) => [
      id,
      {
        ...tpl,
        files: Object.fromEntries(
          Object.entries(tpl.files).map(([path, content]) => [
            path,
            path.endsWith(".ebi") ? formatEbi(content) : content,
          ]),
        ),
      },
    ]),
  );
  const documents = new Map<string, string>();
  for (const { code: locale } of locales) {
    const prefix = localePrefix(locale);
    documents.set("/ebi/" + prefix + "index.html", renderEbiStudio(studioTemplates, locale));
    const pages = localePages.get(locale)!;
    const searchIndex = JSON.stringify(order.map((id) => {
      const { title, searchText } = pages.get(id)!;
      return { id, title, text: searchText };
    })).replaceAll("<", "\\u003c");

    documents.set("/" + prefix + "index.html", renderLanding({ locale, flatpak, homebrew, powershell, obtainium }));
    documents.set("/docs/" + prefix + "search.html", renderPage({
      locale, id: "search", title: messages[locale].searchTitle, pages, headings: [], searchIndex,
    }));
    for (let index = 0; index < order.length; index++) {
      const id = order[index];
      const page = pages.get(id)!;
      documents.set("/docs/" + prefix + id + ".html", renderPage({
        ...page, locale, pages, previous: order[index - 1], next: order[index + 1],
      }));
    }
  }

  const staticFiles = new Map([
    ["/install.ps1", source + "/install.ps1"],
    ...[...assets].map((file) => ["/docs/" + file, source + "/" + file] as const),
    ...[...iconLicenses].map(([file, path]) => ["/docs/" + file, path] as const),
    ...["playground.css", "syntax.css"].map((file) => ["/docs/_ebi/" + file, ebiWeb + "/" + file] as const),
    ...[...packages.flat(), ...offline].map((file) => [
      "/docs/_ebi/pkg/" + (runtimePaths[file] ?? file), playground + "/pkg/" + file,
    ] as const),
    ...[...icons].map(([name, path]) => ["/docs/_images/" + name, path] as const),
  ]);
  return { documents, staticFiles, pageCount: englishPages.size, localeCount: locales.length };
}

async function bundleScripts() {
  const entries = ["browser", "install", "ebi-studio"] as const;
  const outputs = await Promise.all(entries.map(async (name) => {
    const built = await viteBuild({
      root: import.meta.dir,
      configFile: false,
      publicDir: false,
      logLevel: "warn",
      define: { EBI_RUNTIME_PATHS: JSON.stringify(runtimePaths) },
      build: {
        write: false,
        emptyOutDir: false,
        lib: {
          entry: resolve(import.meta.dir, name + ".ts"),
          formats: ["iife"],
          name: "shrimply_" + name.replaceAll("-", "_"),
          fileName: () => name + ".js",
        },
      },
    });
    const bundles = Array.isArray(built) ? built : [built];
    const chunk = bundles.flatMap((b) => ("output" in b ? b.output : [])).find((o) => o.type === "chunk");
    if (!chunk || chunk.type !== "chunk") throw new Error(`Could not build documentation script ${name}.ts`);
    return [`/docs/_static/${name}.js`, chunk.code] as const;
  }));
  return new Map(outputs);
}

if (import.meta.main) {
  const [{ documents, staticFiles, pageCount, localeCount }, scripts] = await Promise.all([
    renderSite(), bundleScripts(),
  ]);
  await rm(output, { recursive: true, force: true });
  const headers = [
    "/docs/_ebi/pkg/:version/*",
    "  Cache-Control: public, max-age=31536000, immutable",
    ...(origin === "https://shrimply.pages.dev" ? [] : ["", "/*", "  X-Robots-Tag: noindex"]),
    "",
  ].join("\n");
  const installScript = await Bun.file(source + "/install.ps1").text();
  const installDevScript = installScript.replace("Soirihiroka.Shrimply.Tumbleweed", "Soirihiroka.Shrimply.Dev");
  if (installDevScript === installScript) throw new Error("install.ps1 is missing the Tumbleweed WinGet package ID");
  await Promise.all([
    Bun.write(output + "/_headers", headers),
    Bun.write(output + "/install-dev.ps1", installDevScript),
    ...[...documents, ...scripts].map(([path, contents]) => Bun.write(output + path, contents)),
    ...[...staticFiles].map(([path, file]) => Bun.write(output + path, Bun.file(file))),
  ]);
  console.log(`Prerendered ${pageCount} documentation pages across ${localeCount} languages into docs/build/docs`);
}
