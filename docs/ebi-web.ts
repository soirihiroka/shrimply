import { chmod, mkdir, readdir, rename, rm } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import type { EbiCodeTools } from "../editor/crates/ebi/web/code-highlight";
import { ebiRuntimeKey } from "./ebi-runtime-key";

const workspace = resolve(import.meta.dir, "../editor/crates/ebi");
const target = "wasm32-unknown-unknown";
const output = join(workspace, "target", "docs-web");
const pkg = join(output, "pkg");

function command(args: string[]) {
  return Bun.spawnSync(args, { cwd: workspace, stderr: "inherit" });
}

async function run(args: string[], error: string) {
  const command = Bun.spawn(args, { cwd: workspace, stdin: "inherit", stdout: "inherit", stderr: "inherit" });
  if (await command.exited !== 0) throw new Error(error);
}

async function findBindgen() {
  const lock = await Bun.file(join(workspace, "Cargo.lock")).text();
  const version = lock.match(/^name = "wasm-bindgen"\nversion = "([^"]+)"/m)?.[1];
  if (!version) throw new Error("Missing the locked wasm-bindgen version");

  const installed = Bun.env.WASM_BINDGEN ?? Bun.which("wasm-bindgen");
  if (installed && command([installed, "--version"]).stdout.toString().trim() === "wasm-bindgen " + version) {
    return installed;
  }

  const platform = {
    "linux-x64": "x86_64-unknown-linux-musl",
    "linux-arm64": "aarch64-unknown-linux-gnu",
    "darwin-x64": "x86_64-apple-darwin",
    "darwin-arm64": "aarch64-apple-darwin",
  }[process.platform + "-" + process.arch];
  if (!platform || Bun.env.WASM_BINDGEN) {
    throw new Error("The docs build requires wasm-bindgen " + version);
  }

  const directory = join(workspace, "target", "web-tools", version);
  const binary = join(directory, "wasm-bindgen");
  if (await Bun.file(binary).exists()) return binary;
  const archiveName = "wasm-bindgen-" + version + "-" + platform;
  const response = await fetch("https://github.com/wasm-bindgen/wasm-bindgen/releases/download/" + version + "/" + archiveName + ".tar.gz");
  if (!response.ok) throw new Error("Could not download wasm-bindgen " + version + " (HTTP " + response.status + ")");
  const archive = new Bun.Archive(await response.arrayBuffer());
  const file = (await archive.files("**/wasm-bindgen")).get(archiveName + "/wasm-bindgen");
  if (!file) throw new Error("The wasm-bindgen archive did not contain its CLI");
  await mkdir(directory, { recursive: true });
  const temporary = binary + "." + process.pid;
  await Bun.write(temporary, file);
  await chmod(temporary, 0o755);
  await rename(temporary, binary);
  return binary;
}

async function buildRuntime() {
  const targetLibdir = command(["rustc", "--print", "target-libdir", "--target", target]);
  if (!targetLibdir.success) throw new Error("Could not locate the Ebi Rust toolchain");
  const libraries = await readdir(targetLibdir.stdout.toString().trim()).catch(() => []);
  if (!libraries.some((file) => file.startsWith("libstd-"))) {
    await run(["rustup", "target", "add", target], "Could not install the Ebi WebAssembly target");
  }
  await run(
    ["make", "web-bindings", "web-video", "WEB_OUTPUT=" + output, "WASM_BINDGEN=" + await findBindgen()],
    "Could not build the Ebi WebAssembly runtime",
  );

  // Browsers block module imports and fetch() from file pages. Pack a classic script for those pages.
  const local = join(pkg, "local-runtime.entry.js");
  const gzip = Buffer.from(await Bun.file(join(pkg, "ebi_web_bg.wasm.gz")).bytes()).toString("base64");
  await Bun.write(local, `import init, { CodeEditor, EditorGpu, Evaluator, Player, configure_video_worker, format_source, highlight_source, load_editor_font } from "./ebi_web.js";
window.ebiLocal = { default: init, CodeEditor, EditorGpu, Evaluator, Player, configure_video_worker, format_source, highlight_source, load_editor_font, gzip: ${JSON.stringify(gzip)} };`);
  try {
    const localBuild = await Bun.build({
      entrypoints: [local],
      outdir: pkg,
      naming: "ebi_web_local.js",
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
export const bindings = ["ebi_web.js", "ebi_web_bg.wasm", "ebi_web_bg.wasm.gz", "ebi_web_local.js",
  "ika-video-worker.js", "ika-ffmpeg.js", "ika-ffmpeg.wasm"];
const ready = await stamp.exists() && (await stamp.text()) === key &&
  (await Promise.all(bindings.map((file) => Bun.file(join(pkg, file)).exists()))).every(Boolean);
if (ready) {
  console.log("Reusing the Ebi WebAssembly runtime");
} else {
  await rm(stampPath, { force: true });
  await buildRuntime();
  await Bun.write(stamp, key);
}
export const ebiCodeTools = await import(pathToFileURL(join(pkg, "ebi_web.js")).href) as EbiCodeTools & {
  initSync(options: { module: Uint8Array }): unknown;
};
ebiCodeTools.initSync({ module: await Bun.file(join(pkg, "ebi_web_bg.wasm")).bytes() });

export const playground = output;
