import { resolve } from "node:path";

const repository = resolve(import.meta.dir, "..");

export async function ebiRuntimeKey() {
  // Local crates in the ebi-web dependency graph for wasm32-unknown-unknown.
  const crates = [
    ...["core", "data", "editor", "lang", "render", "runtime", "web"]
      .map((name) => "editor/crates/ebi/crates/ebi-" + name),
    "editor/crates/ika",
    ...["2d", "animation", "compositing", "image", "layout", "wgpu"]
      .map((name) => "editor/crates/ika/crates/ika-" + name),
    "core/crates/ika-fonts",
    "editor/crates/ika-icons",
    "editor/crates/gpu/slang/slang-build",
    "editor/crates/nori",
    "editor/crates/nori-theme",
    "core/crates/panko",
    "core/crates/panko/crates/panko-core",
    "core/crates/panko/crates/panko-geometry",
    "core/crates/panko/crates/panko-interpolation",
    "core/crates/project-types",
    "core/crates/resource-pipeline",
    "vendor/libcodec/shrimply-prores",
  ];
  const files = [
    ".cargo/config.toml",
    "Cargo.toml",
    "core/Cargo.toml",
    "rust-toolchain.toml",
    "editor/crates/ebi/Cargo.toml",
    "editor/crates/ebi/Cargo.lock",
    "editor/crates/ebi/Makefile",
    "editor/crates/ebi/web/grammar-builtins.h",
    "editor/crates/ebi/web/wasm-cc",
    "editor/crates/ika/crates/ika-video/Cargo.toml",
    "editor/crates/ika/crates/ika-video/Makefile",
    "editor/crates/ika/crates/ika-video/src/browser.rs",
    "editor/crates/ika/crates/ika-video/src/browser/av1.rs",
    "editor/crates/ika/crates/ika-video/src/lib.rs",
    "editor/crates/ika/crates/ika-video/web/worker.ts",
    "vendor/libcodec/shrimply-video-codec/src/web.c",
    "vendor/libcodec/shrimply-decode/av1/split.c",
    "vendor/libcodec/shrimply-decode/av1/grain.c",
    "vendor/libcodec/shrimply-decode/av1/src/grain.wgsl",
    "docs/ebi-runtime-key.ts",
    "docs/ebi-web.ts",
    ...[
      "assets/icons/**/*.svg",
      "external/adwaita-icon-theme/Adwaita/{symbolic,scalable}/**/*.svg",
      "external/adwaita-icon-theme/Adwaita/16x16/**/*.png",
      "external/icon-development-kit/icons/**/*.svg",
      "editor/crates/ika-icons/catalogs/*.tsv.gz",
    ].flatMap((pattern) => [...new Bun.Glob(pattern).scanSync({ cwd: repository })]),
    ...crates.flatMap((dir) => [
      dir + "/Cargo.toml",
      ...["build.rs", "compiler.cpp", "shader_adapter.rs", "shaders/**/*", "src/**/*"].flatMap((suffix) =>
        [...new Bun.Glob(dir + "/" + suffix).scanSync({ cwd: repository, dot: true })]),
    ]),
  ];
  const hash = new Bun.CryptoHasher("sha256");
  hash.update(JSON.stringify([
    Bun.version, process.platform, process.arch,
    Bun.env.RUSTUP_TOOLCHAIN, Bun.env.RUSTFLAGS, Bun.env.CARGO_ENCODED_RUSTFLAGS,
    Bun.env.CC_wasm32_unknown_unknown, Bun.env.CFLAGS_wasm32_unknown_unknown,
    Bun.env.EMSDK_VERSION, Bun.env.WEB_PROFILE,
  ]));
  const ffmpeg = Bun.spawnSync(["git", "rev-parse", "HEAD:external/ffmpeg"], { cwd: repository });
  if (!ffmpeg.success) throw new Error("Could not read the FFmpeg dependency revision");
  hash.update(ffmpeg.stdout);
  for (const path of files.sort()) {
    const bytes = await Bun.file(resolve(repository, path)).bytes();
    hash.update(path + "\0" + bytes.length + "\0");
    hash.update(bytes);
  }
  return hash.digest("hex");
}

if (import.meta.main) console.log(await ebiRuntimeKey());
