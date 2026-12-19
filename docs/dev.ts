import { createReadStream } from "node:fs";
import { resolve } from "node:path";
import { createServer, normalizePath } from "vite";
import { ebiWeb, localesDir, renderSite, source } from "./build";

const ebiStyles = "/@fs/" + normalizePath(ebiWeb).replace(/^\//, "") + "/playground.css";
const docsSource = normalizePath(source) + "/";
const docsLocales = normalizePath(localesDir) + "/";
const htmlAssets = new HTMLRewriter()
  .on("script[src]", {
    element(script) {
      const entry = script.getAttribute("src")?.match(/(?:^|\/)(browser|install|ebi-studio)\.js$/);
      if (!entry) return;
      script.setAttribute("src", "/" + entry[1] + ".ts");
      script.setAttribute("type", "module");
      script.removeAttribute("defer");
    },
  })
  .on('link[rel="stylesheet"]', {
    element(link) {
      const href = link.getAttribute("href");
      if (href?.endsWith("/docs.css")) link.setAttribute("href", "/source/_static/docs.css");
      if (href?.endsWith("/ebi-studio.css")) link.setAttribute("href", "/source/_static/ebi-studio.css");
      if (href?.endsWith("/playground.css")) link.setAttribute("href", ebiStyles);
    },
  });

let site: ReturnType<typeof renderSite> | undefined;
const server = await createServer({
  root: import.meta.dir,
  configFile: false,
  appType: "custom",
  publicDir: false,
  server: {
    host: "127.0.0.1",
    fs: { allow: [import.meta.dir, ebiWeb] },
    watch: { ignored: ["**/build/**", "**/.venv/**"] },
  },
  resolve: { alias: { "../_ebi/syntax.css": resolve(ebiWeb, "syntax.css") } },
  optimizeDeps: { entries: ["browser.ts", "install.ts", "ebi-studio.ts"] },
  plugins: [{
    name: "shrimply-docs",
    configureServer(vite) {
      vite.watcher.on("all", (event, file) => {
        const path = normalizePath(file);
        if ((!path.startsWith(docsSource) && !path.startsWith(docsLocales)) || path.endsWith(".toml") || !["add", "change", "unlink"].includes(event)) return;
        if (event !== "change" || path.endsWith(".md") || path.endsWith(".ebi")) site = undefined;
        if (!path.endsWith(".css")) vite.ws.send({ type: "full-reload" });
      });
      return () => vite.middlewares.use(async (request, response, next) => {
        if (request.method !== "GET" && request.method !== "HEAD") return next();
        const url = new URL(request.url!, "http://localhost");
        response.setHeader("Cache-Control", "no-store");
        try {
          const path = decodeURIComponent(url.pathname);
          const { documents, staticFiles } = await (site ??= renderSite());
          if (documents.has(path + "/index.html")) {
            response.writeHead(302, { Location: path + "/" + url.search }).end();
            return;
          }
          const key = path.endsWith("/") ? path + "index.html" : path;
          const html = documents.get(key) ?? documents.get(key + ".html");
          if (html) {
            const page = await htmlAssets.transform(new Response(html)).text();
            response.setHeader("Content-Type", "text/html; charset=utf-8");
            response.end(await vite.transformIndexHtml(url.pathname, page));
            return;
          }
          const asset = staticFiles.get(path);
          if (!asset) return next();
          response.setHeader("Content-Type", Bun.file(asset).type);
          const stream = createReadStream(asset);
          response.on("close", () => stream.destroy());
          stream.on("error", (error) => {
            if (response.headersSent) response.destroy(error);
            else next(error);
          });
          stream.pipe(response);
        } catch (error) {
          console.error(error);
          response.writeHead(500, { "Content-Type": "text/html; charset=utf-8" }).end(
            await vite.transformIndexHtml(url.pathname, "<html><head></head><body><pre>" +
              Bun.escapeHTML(String(error)) + "</pre></body></html>"),
          );
        }
      });
    },
  }],
});
await server.listen();
server.printUrls();
