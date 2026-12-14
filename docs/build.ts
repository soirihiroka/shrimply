import { rm } from "node:fs/promises";
import { basename, posix, resolve, sep } from "node:path";
import { playgroundMarkup, type PlaygroundMode } from "../editor/crates/ebi/web/playground-markup";
import { bindings, ebiCodeTools, playground } from "./ebi-web";
import { highlightCode } from "./highlight";
import { movedPages, pageTree, sections } from "./navigation";
import { renderLanding, renderPage, type Heading } from "./page";

export const source = import.meta.dir + "/source";
export const ebiWeb = resolve(import.meta.dir, "../editor/crates/ebi/web");
const output = import.meta.dir + "/build";
const site = "https://docs.invalid";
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

export async function renderSite() {
  const files = new Set(Array.from(new Bun.Glob("**/*").scanSync(source), (file) => file.replaceAll(sep, "/")));
  const assets = new Set([...files].filter((file) => /^(?:_static|img)\//.test(file)));
  const icons = new Map<string, string>();
  const errors: string[] = [];

  const pages = new Map(await Promise.all(
    [...files].filter((file) => file.endsWith(".md")).sort().map(async (file) => {
      const id = file.slice(0, -3);
      const markdown = await Bun.file(source + "/" + file).text();
      const headings: Heading[] = [];
      const codeBlocks: { code: string; language: string }[] = [];
      let installCommands: string | undefined;
      let obtainium: string | undefined;
      const searchText = Bun.markdown.render(markdown, {
        heading(title, { id, level }) {
          if (id) headings.push({ id, title, level });
          return title + "\n";
        },
        paragraph: (text) => text + "\n",
        listItem: (text) => text + "\n",
        tr: (text) => text + "\n",
        td: (text) => text + " ",
        th: (text) => text + " ",
        code(text, info) {
          if (!installCommands && info?.language === "console" && (id === "editor/linux" || id === "editor/macos")) {
            const commands = text.match(/^\$ (?:flatpak|brew) install .+$/gm);
            installCommands = commands?.map((command) => command.slice(2)).join("\n");
          }
          if (!installCommands && id === "editor/windows" && info?.language === "powershell") {
            installCommands = text.trim().match(/^irm https:\/\/\S+ \| iex$/)?.[0];
          }
          codeBlocks.push({ code: text, language: info?.language?.toLowerCase() ?? "" });
          return text + "\n";
        },
        html: () => "",
      }, headingOptions).replace(/\s+/g, " ").trim();

      const title = headings.shift();
      if (title?.level !== 1 || headings.some(({ level }) => level === 1)) {
        throw new Error(file + " must have exactly one level-one heading");
      }

      const ids = new Set<string>();
      const links: URL[] = [];
      const base = new URL(file, site);
      let codeIndex = 0;
      let animationCount = 0;
      const html = new HTMLRewriter()
        .on("pre", {
          async element(element) {
            const block = codeBlocks[codeIndex++];
            if (!block) throw new Error(file + " contains code outside a Markdown fence");
            const { language } = block;
            if (!language || language === "text" || language === "plain") return;
            const mode = playgroundModes.get(language);
            let code = block.code;
            let html: string;
            try {
              if (language === "ebi-scene") {
                const scene = posix.normalize(posix.join(posix.dirname(file), code.trim()));
                if (!scene.startsWith("ebi/scenes/") || !scene.endsWith(".ebi") || !files.has(scene)) {
                  throw new Error("Unknown Ebi scene " + scene);
                }
                assets.add(scene);
                code = await Bun.file(source + "/" + scene).text();
              }
              if (mode || language === "ebi") code = ebiCodeTools.format_source(code);
              html = highlightCode(code, mode ? "ebi" : language);
            } catch (cause) {
              throw new Error(`Could not render ${language} code block ${codeIndex} in ${file}`, { cause });
            }
            if (mode) {
              const active = mode !== "animation" || animationCount++ === 0;
              const widget = playgroundMarkup(code, mode, { highlighted: html, active });
              element.replace(`<div class="ebi-widget">${widget}</div>`, { html: true });
            } else {
              element.setInnerContent(`<code class="language-${Bun.escapeHTML(language)}">${html}</code>`, { html: true });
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
            const id = element.getAttribute("id")!;
            if (ids.has(id)) errors.push(file + " has duplicate anchor #" + id);
            ids.add(id);
          },
        })
        .on("a[href]", {
          element(element) {
            const href = element.getAttribute("href")!;
            const url = new URL(href, base);
            if (id === "editor/android" && url.hostname === "apps.obtainium.imranr.dev") obtainium = url.href;
            if (url.origin !== site) return;
            links.push(url);
            const path = href.split(/[?#]/, 1)[0];
            if (path.endsWith(".md")) element.setAttribute("href", path.slice(0, -3) + ".html" + href.slice(path.length));
          },
        })
        .on("img[src]", {
          async element(element) {
            const src = element.getAttribute("src")!;
            const url = new URL(src, base);
            if (url.origin !== site) return;
            const path = resolve(source, posix.dirname(file), decodeURIComponent(src.split(/[?#]/)[0]));
            if (!iconRoots.some((root) => path.startsWith(root))) {
              links.push(url);
              return;
            }

            const name = basename(path);
            if (!await Bun.file(path).exists()) {
              errors.push(file + " references missing icon " + src);
            } else if (icons.has(name) && icons.get(name) !== path) {
              errors.push(file + " references an icon with a duplicate filename " + name);
            } else {
              icons.set(name, path);
              element.setAttribute("src", posix.relative(posix.dirname(file), "_images/" + name));
            }
          },
        })
        .transform(new Response(Bun.markdown.html(markdown, headingOptions)));

      const rendered = await html.text();
      if (codeIndex !== codeBlocks.length) throw new Error(file + " contains an unprocessed code fence");
      return [id, {
        id, title: title.title, headings, searchText, ids, links, html: rendered, installCommands, obtainium,
      }] as const;
    }),
  ));

  for (const page of pages.values()) {
    for (const url of page.links) {
      const path = decodeURIComponent(url.pathname.slice(1)) || "index.md";
      const file = path.replace(/\.html$/, ".md");
      if (file.endsWith(".md") ? !files.has(file) : !assets.has(file) && !iconLicenses.has(file)) {
        errors.push(page.id + ".md links to missing file " + path);
      } else if (url.hash && file.endsWith(".md")) {
        const id = decodeURIComponent(url.hash.slice(1));
        if (!pages.get(file.slice(0, -3))?.ids.has(id)) {
          errors.push(page.id + ".md links to missing anchor " + path + url.hash);
        }
      }
    }
  }

  const order = ["index", ...sections.flatMap(({ pages }) => pages.flatMap(pageTree))];
  const ordered = new Set(order);
  if (ordered.size !== order.length) errors.push("Navigation lists a page more than once");
  for (const id of order) {
    if (!pages.has(id)) errors.push("Navigation lists missing page " + id);
  }
  for (const id of pages.keys()) {
    if (!ordered.has(id)) errors.push("Navigation omits " + id);
  }
  for (const [from, to] of movedPages) {
    if (!pages.has(to)) errors.push("Redirect from " + from + " points to missing page " + to);
  }
  if (errors.length) throw new Error(errors.join("\n"));

  const flatpak = pages.get("editor/linux")?.installCommands;
  const homebrew = pages.get("editor/macos")?.installCommands;
  const powershell = pages.get("editor/windows")?.installCommands;
  const obtainium = pages.get("editor/android")?.obtainium;
  if (!flatpak || !homebrew || !powershell || !obtainium) throw new Error("Missing homepage installation instructions in the platform guides");

  const searchIndex = JSON.stringify(order.map((id) => {
    const { title, searchText } = pages.get(id)!;
    return { id, title, text: searchText };
  })).replaceAll("<", "\\u003c");
  const search = renderPage({ id: "search", title: "Search", pages, headings: [], searchIndex });
  const routes = new Map([...order, "search"].map((id) => [id, id] as const));
  for (const [from, to] of movedPages) routes.set(from, to);
  const redirects = new Map([...routes].flatMap(([id, to]) => {
    const path = "/" + id;
    const directory = path.endsWith("/index") ? path.slice(0, -5) : "";
    const target = "/docs/" + to.replace(/(^|\/)index$/, "$1");
    const aliases = [path, path + ".html", path + "/"];
    if (directory && directory !== "/") aliases.push(directory, directory.slice(0, -1));
    if (id !== to) aliases.push(...aliases.map((alias) => "/docs" + alias));
    return aliases.map((alias) => [alias, target] as const);
  }));
  const documents = new Map([
    ["/index.html", renderLanding({ flatpak, homebrew, powershell, obtainium })],
    ["/docs/search.html", search],
    ...order.map((id, index) => {
      const page = pages.get(id)!;
      const html = renderPage({ ...page, pages, previous: order[index - 1], next: order[index + 1] });
      return ["/docs/" + id + ".html", html] as const;
    }),
  ]);
  const staticFiles = new Map([
    ["/install.ps1", source + "/install.ps1"],
    ...[...assets].map((file) => ["/docs/" + file, source + "/" + file] as const),
    ...[...iconLicenses].map(([file, path]) => ["/docs/" + file, path] as const),
    ...["playground.css", "syntax.css"].map((file) => ["/docs/_ebi/" + file, ebiWeb + "/" + file] as const),
    ...bindings.filter((file) => file !== "ebi_web_bg.wasm")
      .map((file) => ["/docs/_ebi/pkg/" + file, playground + "/pkg/" + file] as const),
    ...[...icons].map(([name, path]) => ["/docs/_images/" + name, path] as const),
  ]);
  return { documents, staticFiles, redirects, pageCount: pages.size };
}

async function bundleScripts() {
  const scripts = await Bun.build({
    entrypoints: [import.meta.dir + "/browser.ts", import.meta.dir + "/install.ts"],
    target: "browser",
    format: "iife",
    minify: true,
  });
  if (!scripts.success) throw new AggregateError(scripts.logs, "Could not build the documentation scripts");
  return new Map(scripts.outputs.map((script) => ["/docs/_static/" + basename(script.path), script]));
}

if (import.meta.main) {
  const [{ documents, staticFiles, redirects, pageCount }, scripts] = await Promise.all([
    renderSite(), bundleScripts(),
  ]);
  await rm(output, { recursive: true, force: true });
  await Promise.all([
    ...[...documents, ...scripts].map(([path, contents]) => Bun.write(output + path, contents)),
    ...[...staticFiles].map(([path, file]) => Bun.write(output + path, Bun.file(file))),
    Bun.write(output + "/_redirects", [...redirects].map(([from, to]) => from + " " + to + " 301").join("\n") + "\n"),
  ]);
  console.log("Prerendered " + pageCount + " documentation pages and search into docs/build/docs");
}
