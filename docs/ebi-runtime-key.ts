import { resolve } from "node:path";
import { hashRuntimeInputs } from "./wasm-tools";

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
    "core/crates/model-macros",
    "editor/crates/ika-icons",
    "editor/crates/gpu/slang/slang-build",
    "editor/crates/nori",
    "editor/crates/nori/crates/nori-theme",
    "editor/crates/nori/crates/nori-input",
    "core/crates/panko",
    "core/crates/panko/crates/panko-core",
    "core/crates/panko/crates/panko-geometry",
    "core/crates/panko/crates/panko-interpolation",
    "core/crates/project-types",
    "core/crates/resource-pipeline",
    "vendor/libcodec/shrimply-braw",
    "vendor/libcodec/shrimply-prores",
  ];
  const files = [
    ".cargo/config.toml",
    "Cargo.toml",
    "core/Cargo.toml",
    "rust-toolchain.toml",
    "patch/wgpu/vulkan.patch",
    "packaging/native_sources.py",
    "editor/crates/ebi/Cargo.toml",
    "editor/crates/ebi/Cargo.lock",
    "editor/crates/ebi/Makefile",
    "editor/crates/ebi/web/grammar-builtins.h",
    "editor/crates/ebi/web/wasm-cc",
    "editor/crates/ebi/web/wasm.mk",
    "editor/crates/ika/crates/ika-video/Cargo.toml",
    "editor/crates/ika/crates/ika-video/Makefile",
    "editor/crates/ika/crates/ika-video/src/browser.rs",
    "editor/crates/ika/crates/ika-video/src/browser/i420.rs",
    "editor/crates/ika/crates/ika-video/src/lib.rs",
    "editor/crates/ika/crates/ika-video/web/worker.ts",
    "vendor/libcodec/shrimply-video-codec/src/web.c",
    "vendor/libcodec/shrimply-video-codec/src/webcodecs.ts",
    "vendor/libcodec/shrimply-decode/av1/split.c",
    "vendor/libcodec/shrimply-decode/av1/grain.c",
    "vendor/libcodec/shrimply-decode/av1/src/grain.wgsl",
    "docs/ebi-runtime-key.ts",
    "docs/wasm-tools.ts",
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
  return hashRuntimeInputs(repository, ["external/ffmpeg", "external/wgpu"], files);
}

if (import.meta.main) console.log(await ebiRuntimeKey());
