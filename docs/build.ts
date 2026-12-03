import { cp, rm } from "node:fs/promises";
import { basename, posix, resolve, sep } from "node:path";
import { playgroundMarkup } from "../crates/ebi/web/playground-markup";
import { highlightSource, playground } from "./ebi-web";
import { highlightSignature } from "./highlight";
import { pageTree, sections } from "./navigation";
import { renderLanding, renderPage, type Heading } from "./page";

const source = import.meta.dir + "/source";
const output = import.meta.dir + "/build";
const docsOutput = output + "/docs";
const site = "https://docs.invalid";
const headingOptions = { headings: { ids: true, autolink: false } };
const files = new Set(Array.from(new Bun.Glob("**/*").scanSync(source), (file) => file.replaceAll(sep, "/")));
const assets = new Set([...files].filter((file) => /^(?:_static|img)\//.test(file)));
const adwaita = resolve(import.meta.dir, "../external/adwaita-icon-theme/Adwaita/symbolic");
const iconRoots = [resolve(import.meta.dir, "../assets/icons") + sep, adwaita + sep];
const icons = new Map<string, string>();
const errors: string[] = [];
const demos = new Set(["ebi-demo", "ebi-demo-open"]);
const highlighted = new Set(["ebi", ...demos, "ebi-signature", "javascript", "json", "python"]);
const codeSelector = [...highlighted].map((language) => "pre > code.language-" + language).join(", ");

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
        if (!installCommands && info?.language === "console" && (id === "linux" || id === "macos")) {
          const commands = text.match(/^\$ (?:flatpak (?:remote-add|install)|brew install) .+$/gm);
          installCommands = commands?.map((command) => command.slice(2)).join("\n");
        }
        if (info?.language && highlighted.has(info.language)) {
          codeBlocks.push({ code: text, language: info.language });
        }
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
    const html = new HTMLRewriter()
      .on("pre", {
        element(element) {
          const index = codeIndex;
          element.onEndTag((end) => {
            const block = codeBlocks[index];
            if (index === codeIndex || !demos.has(block.language)) return;
            const open = block.language === "ebi-demo-open";
            end.after(
              `<div class="ebi-example">
                <button class="ebi-start" type="button"${open ? " hidden" : ""}>Try example</button>
                <div class="ebi-widget"${open ? "" : " hidden"}>${playgroundMarkup(block.code)}</div>
              </div>`,
              { html: true },
            );
          });
        },
      })
      .on(codeSelector, {
        element(element) {
          const block = codeBlocks[codeIndex++];
          if (!block) throw new Error(file + " contains code outside a Markdown fence");
          const demo = demos.has(block.language);
          if (demo) {
            element.setAttribute("data-ebi-demo", "");
          }
          const html = block.language === "ebi-signature" ? highlightSignature(block.code) : highlightSource(block.code, demo ? "ebi" : block.language).map(([kind, text]) => {
            const safe = Bun.escapeHTML(text);
            return kind ? `<span class="syntax-${kind}">${safe}</span>` : safe;
          }).join("");
          element.setInnerContent(html, { html: true });
        },
      })
      .on("table", {
        element(element) {
          element.before('<div class="table-scroll" tabindex="0">', { html: true });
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
          if (id === "android" && url.hostname === "apps.obtainium.imranr.dev") obtainium = url.href;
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
    if (codeBlocks.filter(({ language }) => language === "ebi-demo-open").length > 1) {
      errors.push(file + " opens more than one demo");
    }
    return [id, {
      id, title: title.title, headings, searchText, ids, links, html: rendered, installCommands, obtainium,
      demos: codeBlocks.some(({ language }) => demos.has(language)),
    }] as const;
  }),
));

for (const page of pages.values()) {
  for (const url of page.links) {
    const path = decodeURIComponent(url.pathname.slice(1)) || "index.md";
    const file = path.replace(/\.html$/, ".md");
    if (file.endsWith(".md") ? !files.has(file) : !assets.has(file)) {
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
if (errors.length) throw new Error(errors.join("\n"));

const flatpak = pages.get("linux")?.installCommands;
const homebrew = pages.get("macos")?.installCommands;
const obtainium = pages.get("android")?.obtainium;
if (!flatpak || !homebrew || !obtainium) throw new Error("Missing homepage installation instructions in the platform guides");

await rm(output, { recursive: true, force: true });
const scripts = await Bun.build({
  entrypoints: [import.meta.dir + "/browser.ts", import.meta.dir + "/install.ts"],
  outdir: docsOutput + "/_static",
  target: "browser",
  format: "iife",
  minify: true,
});
if (!scripts.success) throw new AggregateError(scripts.logs, "Could not build the documentation script");

const searchIndex = JSON.stringify(order.map((id) => {
  const { title, searchText } = pages.get(id)!;
  return { id, title, text: searchText };
})).replaceAll("<", "\\u003c");
const search = renderPage({ id: "search", title: "Search", pages, headings: [], searchIndex });
const redirects = [...order, "search"].flatMap((id) => {
  const path = "/" + id;
  const directory = path.endsWith("/index") ? path.slice(0, -5) : "";
  const target = "/docs" + (directory || path);
  const aliases = [path, path + ".html", path + "/"];
  if (directory && directory !== "/") aliases.push(directory, directory.slice(0, -1));
  return aliases.map((alias) => `${alias} ${target} 301`);
});
await Promise.all([
  Bun.write(output + "/index.html", renderLanding({ flatpak, homebrew, obtainium })),
  Bun.write(output + "/_redirects", redirects.join("\n") + "\n"),
  cp(source + "/_static", docsOutput + "/_static", { recursive: true }),
  cp(source + "/img", docsOutput + "/img", { recursive: true }),
  ...["playground.css", "syntax.css", "pkg/ebi_web.js", "pkg/ebi_web_bg.wasm.gz", "pkg/ebi_web_local.js"]
    .map((file) => Bun.write(docsOutput + "/_ebi/" + file, Bun.file(playground + "/" + file))),
  ...[...icons].map(([name, path]) => Bun.write(docsOutput + "/_images/" + name, Bun.file(path))),
  ...order.map((id, index) => {
    const page = pages.get(id)!;
    const html = renderPage({ ...page, pages, previous: order[index - 1], next: order[index + 1] });
    return Bun.write(docsOutput + "/" + id + ".html", html);
  }),
  Bun.write(docsOutput + "/search.html", search),
]);

console.log("Prerendered " + pages.size + " documentation pages and search into docs/build/docs");
