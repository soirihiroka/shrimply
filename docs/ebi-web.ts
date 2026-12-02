import { chmod, mkdir, readdir, rename } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const workspace = resolve(import.meta.dir, "../crates/ebi");
const target = "wasm32-unknown-unknown";
const output = join(workspace, "target", "docs-web");
const env = { ...Bun.env };

if (env.CF_PAGES === "1" && !Bun.which("rustup")) {
  const tools = join(workspace, "target", "web-tools");
  env.CARGO_HOME = join(tools, "cargo");
  env.RUSTUP_HOME = join(tools, "rustup");
  env.PATH = join(env.CARGO_HOME, "bin") + ":" + env.PATH;
  if (!await Bun.file(join(env.CARGO_HOME, "bin", "rustup")).exists()) {
    const installer = await fetch("https://sh.rustup.rs");
    if (!installer.ok) throw new Error("Could not download the Rust toolchain installer");
    const setup = Bun.spawn(["sh", "-s", "--", "-y", "--no-modify-path", "--default-toolchain", "none"], {
      cwd: workspace, env, stdin: await installer.blob(), stdout: "inherit", stderr: "inherit",
    });
    if (await setup.exited !== 0) throw new Error("Could not install Rust for Cloudflare Pages");
  }
}

function command(args: string[]) {
  return Bun.spawnSync(args, { cwd: workspace, env, stderr: "inherit" });
}

const targetLibdir = command(["rustc", "--print", "target-libdir", "--target", target]);
if (!targetLibdir.success) throw new Error("Could not locate the Ebi Rust toolchain");
const libraries = await readdir(targetLibdir.stdout.toString().trim()).catch(() => []);
if (!libraries.some((file) => file.startsWith("libstd-"))) {
  const addTarget = Bun.spawn(["rustup", "target", "add", target], { cwd: workspace, env, stdin: "inherit", stdout: "inherit", stderr: "inherit" });
  if (await addTarget.exited !== 0) throw new Error("Could not install the Ebi WebAssembly target");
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

const build = Bun.spawn(["make", "web", "WEB_OUTPUT=" + output, "WASM_BINDGEN=" + await findBindgen()], {
  cwd: workspace,
  env,
  stdin: "inherit",
  stdout: "inherit",
  stderr: "inherit",
});
if (await build.exited !== 0) throw new Error("Could not build the Ebi playground");

// Browsers block module imports and fetch() from file pages. Pack a classic script for those pages.
const pkg = join(output, "pkg");
const local = join(pkg, "local-runtime.entry.js");
const gzip = Buffer.from(await Bun.file(join(pkg, "ebi_web_bg.wasm.gz")).bytes()).toString("base64");
await Bun.write(local, `import init, { CodeEditor, Player } from "./ebi_web.js";
window.ebiLocal = { default: init, CodeEditor, Player, gzip: ${JSON.stringify(gzip)} };`);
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

const api = await import(pathToFileURL(join(output, "pkg", "ebi_web.js")).href) as {
  initSync(options: { module: Uint8Array }): unknown;
  highlight_source(source: string, language?: string): [kind: string, text: string][];
};
api.initSync({ module: await Bun.file(join(output, "pkg", "ebi_web_bg.wasm")).bytes() });

export const { highlight_source: highlightSource } = api;
export const playground = output;
