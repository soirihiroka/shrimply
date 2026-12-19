import { rm } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import type { EbiCodeTools } from "../editor/crates/ebi/web/code-highlight";
import { ebiRuntimeKey } from "./ebi-runtime-key";
import { ensureWasmTarget, findBindgen, run } from "./wasm-tools";

const workspace = resolve(import.meta.dir, "../editor/crates/ebi");
const output = join(workspace, "target", "docs-web");
const pkg = join(output, "pkg");
const runtimes = ["ebi_web", "ebi_gl"];

async function buildRuntime() {
  await ensureWasmTarget(workspace, "Ebi");
  const bindgen = await findBindgen(join(workspace, "Cargo.lock"), join(workspace, "target", "web-tools"), workspace);
  await run(
    ["make", "web-bindings", "web-video", "WEB_OUTPUT=" + output, "WASM_BINDGEN=" + bindgen],
    workspace,
    "Could not build the Ebi WebAssembly runtime",
  );
}

async function bundleLocal(name: string) {
  const local = join(pkg, "local-runtime.entry.js");
  const gzip = Buffer.from(await Bun.file(join(pkg, name + "_bg.wasm.gz")).bytes()).toString("base64");
  // Base64 can push a Pages-sized gzip file over the 25 MiB limit. Split the
  // encoded text evenly and reassemble it before decoding on file:// pages.
  const split = gzip.length / 2;
  await Bun.write(join(pkg, name + "_local.1.js"), `window.ebiLocal.gzip += ${JSON.stringify(gzip.slice(split))};`);
  await Bun.write(local, `import init, { CodeEditor, EditorGpu, Evaluator, Player, configure_video_worker, export_zip, format_source, highlight_source, import_zip, load_editor_font } from "./${name}.js";
window.ebiLocal = { default: init, CodeEditor, EditorGpu, Evaluator, Player, configure_video_worker, export_zip, format_source, highlight_source, import_zip, load_editor_font, gzip: ${JSON.stringify(gzip.slice(0, split))} };`);
  try {
    const localBuild = await Bun.build({
      entrypoints: [local],
      outdir: pkg,
      naming: name + "_local.js",
      target: "browser",
      format: "iife",
      minify: true,
      define: { "import.meta.url": "document.currentScript.src" },
    });
    if (!localBuild.success) throw new AggregateError(localBuild.logs, "Could not bundle Ebi for local docs");
  } finally {
    await rm(local, { force: true });
  }
}

const stampPath = join(pkg, "runtime-key");
const stamp = Bun.file(stampPath);
const key = await ebiRuntimeKey();
// The worker loads FFmpeg relative to its own URL. Version those files together.
export const packages = [
  ...runtimes.map((name) => [name + ".js", name + "_bg.wasm.gz"]),
  ["ika-video-worker.js", "ika-ffmpeg.js", "ika-ffmpeg.wasm"],
];
const compiled = [...packages.flat(), "ebi_web_bg.wasm"];
const ready = await stamp.exists() && (await stamp.text()) === key &&
  (await Promise.all(compiled.map((file) => Bun.file(join(pkg, file)).exists()))).every(Boolean);
if (ready) {
  console.log("Reusing the Ebi WebAssembly runtime");
} else {
  await rm(stampPath, { force: true });
  await buildRuntime();
  await Bun.write(stamp, key);
}
// Package file:// scripts from the cached runtime without recompiling Wasm.
for (const name of runtimes) await bundleLocal(name);
export const offline = runtimes.flatMap((name) => [name + "_local.js", name + "_local.1.js"]);

export const ebiCodeTools = await import(pathToFileURL(join(pkg, "ebi_web.js")).href) as EbiCodeTools & {
  initSync(options: { module: Uint8Array }): unknown;
};
ebiCodeTools.initSync({ module: await Bun.file(join(pkg, "ebi_web_bg.wasm")).bytes() });

export const playground = output;
