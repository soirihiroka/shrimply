import { existsSync } from "node:fs";
import { mkdir, rm } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { ensureWasmTarget, findBindgen, hashRuntimeInputs, run } from "./wasm-tools";

const repository = resolve(import.meta.dir, "..");
const webDir = join(resolve(repository, Bun.env.CARGO_TARGET_DIR || "target"), "nori-web");
const siteDir = join(webDir, "site");
const pagesDir = join(webDir, "pages");
const wasmFile = "shrimply-nori_bg.wasm";
// Keep every static asset well under Cloudflare Pages' 25 MiB per-file limit.
const chunkBytes = 20 * 1024 * 1024;
const pagesFileLimit = 25 * 1024 * 1024;
const submodules = [
  "external/adwaita-icon-theme",
  "external/icon-development-kit",
  "external/ffmpeg",
  "external/vorbis",
  "external/opus",
  "external/libvpx",
  "external/x264",
  "external/x265",
  "external/aom",
  "external/winit",
  "external/wgpu",
  "external/vtracer",
] as const;
const ignoredPrefixes = [
  "vendor/nonfree-codec/",
  "editor/crates/binaries/editor-android/",
  "editor/crates/ebi/editors/",
];

export async function editorRuntimeKey() {
  const inputs = [
    ".cargo/config.toml",
    "Cargo.toml",
    "Cargo.lock",
    "Makefile",
    "rust-toolchain.toml",
    "external/winit.patch",
    "external/wgpu.patch",
    "packaging/winit.py",
    "packaging/nori-web-assets.py",
    "packaging/nori-web-codecs.py",
    "packaging/native_sources.py",
    "docs/editor-web.ts",
    "docs/wasm-tools.ts",
    "assets",
    "packaging/macos/Shrimply.icon/Assets/Shrimp.svg",
    "packaging/macos/Shrimply.icon/Assets/Eye.svg",
    "packaging/macos/dev/Shrimply.icon/Assets/Shrimp.svg",
    "core",
    "editor",
    "vendor",
  ];
  const listed = Bun.spawnSync(
    ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", ...inputs],
    { cwd: repository, stderr: "inherit" },
  );
  if (!listed.success) throw new Error("Could not list web editor source files");
  const files = listed.stdout.toString().split("\0").filter((path) =>
    path
    && !path.endsWith(".md")
    && !/^editor\/crates\/ebi\/web\/.*\.(ts|html|css)$/.test(path)
    && !ignoredPrefixes.some((prefix) => path.startsWith(prefix))
    && existsSync(resolve(repository, path)),
  );
  return hashRuntimeInputs(repository, submodules, files, [Bun.env.SHRIMPLY_RELEASE_CHANNEL]);
}

async function buildEditor() {
  await ensureWasmTarget(repository, "Shrimply");
  const bindgen = await findBindgen(
    join(repository, "Cargo.lock"),
    join(repository, "editor", "crates", "ebi", "target", "web-tools"),
    repository,
  );
  await run(
    ["make", "nori-web", "NORI_WEB_DIR=" + webDir, "WASM_BINDGEN=" + bindgen],
    repository,
    "Could not build the Shrimply web editor",
  );
}

function renderHostedIndex(template: string, parts: readonly string[]) {
  const charset = '<meta charset="utf-8">';
  if (!template.includes(charset)) throw new Error("Editor web index.html is missing its charset tag");
  const initCall = "await init()";
  if (!template.includes(initCall)) throw new Error("Editor web index.html is missing its init call");

  const loader = `const parts = ${JSON.stringify(parts)}
const loadWasm = async () => {
  const responses = await Promise.all(parts.map(async part => {
    const response = await fetch(part)
    if (!response.ok || !response.body) throw new Error(\`Could not load \${part} (HTTP \${response.status})\`)
    return response
  }))
  let index = 0
  let reader
  const cancelRemaining = reason => {
    const start = reader ? index + 1 : index
    reader?.cancel(reason).catch(() => {})
    reader = undefined
    for (let i = start; i < responses.length; i++) responses[i].body.cancel(reason).catch(() => {})
  }
  const stream = new ReadableStream({
    async pull(controller) {
      try {
        while (index < responses.length) {
          reader ??= responses[index].body.getReader()
          const { done, value } = await reader.read()
          if (!done) { controller.enqueue(value); return }
          reader.releaseLock()
          reader = undefined
          index++
        }
        controller.close()
      } catch (error) {
        cancelRemaining(error)
        controller.error(error)
      }
    },
    cancel: cancelRemaining,
  }).pipeThrough(new DecompressionStream("gzip"))
  return new Response(stream, { headers: { "Content-Type": "application/wasm" } })
}
await init({ module_or_path: await loadWasm() })`;

  return template
    .replace(charset, `${charset}\n<base href="/editor/">`)
    .replace(initCall, () => loader);
}

export async function stagePages() {
  const wasmPath = join(siteDir, wasmFile);
  const indexPath = join(siteDir, "index.html");
  if (!existsSync(wasmPath) || !existsSync(indexPath)) {
    throw new Error("Missing built web editor output in target/nori-web/site");
  }

  await rm(pagesDir, { recursive: true, force: true });
  await mkdir(pagesDir, { recursive: true });

  for (const relative of new Bun.Glob("**/*").scanSync({ cwd: siteDir, onlyFiles: true })) {
    if (relative === wasmFile || relative === "index.html" || relative.endsWith(".d.ts")) continue;
    const destination = join(pagesDir, relative);
    await mkdir(dirname(destination), { recursive: true });
    await Bun.write(destination, Bun.file(join(siteDir, relative)));
  }

  const compressed = Bun.gzipSync(await Bun.file(wasmPath).bytes(), { level: 9 });
  // An HTTP cache can retain one chunk while revalidating another across releases.
  const version = Bun.hash(compressed).toString(16);
  const parts: string[] = [];
  if (compressed.byteLength <= chunkBytes) {
    const name = wasmFile + ".gz";
    await Bun.write(join(pagesDir, name), compressed);
    parts.push("./" + name);
  } else {
    for (let offset = 0, part = 0; offset < compressed.byteLength; offset += chunkBytes, part++) {
      const name = `${wasmFile}.gz.${part}`;
      await Bun.write(join(pagesDir, name), compressed.subarray(offset, offset + chunkBytes));
      parts.push("./" + name);
    }
  }

  const index = renderHostedIndex(await Bun.file(indexPath).text(), parts.map(part => `${part}?v=${version}`))
    .replace("./shrimply-nori.js", `./shrimply-nori.js?v=${version}`)
    .replace("./shrimply.svg", `./shrimply.svg?v=${version}`);
  await Bun.write(join(pagesDir, "index.html"), index);

  for (const relative of new Bun.Glob("**/*").scanSync({ cwd: pagesDir, onlyFiles: true })) {
    const size = Bun.file(join(pagesDir, relative)).size;
    if (size >= pagesFileLimit) {
      throw new Error(`Hosted editor file ${relative} (${size} bytes) exceeds Cloudflare Pages' 25 MiB limit`);
    }
  }
  console.log(`Packaged web editor into ${pagesDir} (${parts.length} gzip wasm part${parts.length === 1 ? "" : "s"}, ${(compressed.byteLength / 1024 / 1024).toFixed(2)} MiB total)`);
}

if (import.meta.main) {
  const flag = Bun.argv[2];
  if (flag === "--key") {
    console.log(await editorRuntimeKey());
  } else if (flag === "--stage-only") {
    await stagePages();
  } else if (!flag) {
    await buildEditor();
    await stagePages();
  } else {
    throw new Error("Unknown argument: " + flag);
  }
}
