import { lstatSync, readlinkSync } from "node:fs";
import { chmod, mkdir, readdir, rename } from "node:fs/promises";
import { join, resolve } from "node:path";

const wasmTarget = "wasm32-unknown-unknown";

export async function run(args: string[], cwd: string, error: string) {
  const command = Bun.spawn(args, { cwd, stdin: "inherit", stdout: "inherit", stderr: "inherit" });
  if (await command.exited !== 0) throw new Error(error);
}

export async function ensureWasmTarget(cwd: string, label: string) {
  const targetLibdir = Bun.spawnSync(["rustc", "--print", "target-libdir", "--target", wasmTarget], { cwd, stderr: "inherit" });
  if (!targetLibdir.success) throw new Error(`Could not locate the ${label} Rust toolchain`);
  const libraries = await readdir(targetLibdir.stdout.toString().trim()).catch(() => []);
  if (!libraries.some((file) => file.startsWith("libstd-"))) {
    await run(["rustup", "target", "add", wasmTarget], cwd, `Could not install the ${label} WebAssembly target`);
  }
}

export async function findBindgen(lockfile: string, toolsDir: string, cwd: string) {
  const lock = await Bun.file(lockfile).text();
  const version = lock.match(/^name = "wasm-bindgen"\nversion = "([^"]+)"/m)?.[1];
  if (!version) throw new Error("Missing the locked wasm-bindgen version");

  const installed = Bun.env.WASM_BINDGEN ?? Bun.which("wasm-bindgen");
  if (installed && Bun.spawnSync([installed, "--version"], { cwd, stderr: "inherit" }).stdout.toString().trim() === "wasm-bindgen " + version) {
    return installed;
  }

  const platform = {
    "linux-x64": "x86_64-unknown-linux-musl",
    "linux-arm64": "aarch64-unknown-linux-gnu",
    "darwin-x64": "x86_64-apple-darwin",
    "darwin-arm64": "aarch64-apple-darwin",
  }[process.platform + "-" + process.arch];
  if (!platform || Bun.env.WASM_BINDGEN) {
    throw new Error("The web build requires wasm-bindgen " + version);
  }

  const directory = join(toolsDir, version);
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

export async function hashRuntimeInputs(
  repository: string,
  submodules: readonly string[],
  files: readonly string[],
  extra: readonly (string | undefined)[] = [],
) {
  const hash = new Bun.CryptoHasher("sha256");
  hash.update(JSON.stringify([
    Bun.version, process.platform, process.arch,
    Bun.env.RUSTUP_TOOLCHAIN, Bun.env.RUSTFLAGS, Bun.env.CARGO_ENCODED_RUSTFLAGS,
    Bun.env.CC_wasm32_unknown_unknown, Bun.env.CFLAGS_wasm32_unknown_unknown,
    Bun.env.EMSDK_VERSION, Bun.env.WEB_PROFILE, ...extra,
  ]));
  for (const submodule of submodules) {
    const rev = Bun.spawnSync(["git", "rev-parse", "HEAD:" + submodule], { cwd: repository });
    if (!rev.success) throw new Error("Could not read the " + submodule + " dependency revision");
    hash.update(rev.stdout);
  }
  for (const path of [...new Set(files)].sort()) {
    const full = resolve(repository, path);
    const stat = lstatSync(full);
    if (stat.isSymbolicLink()) {
      const target = readlinkSync(full);
      hash.update(path + "\0l\0" + target + "\0");
    } else if (stat.isFile()) {
      const bytes = await Bun.file(full).bytes();
      hash.update(path + "\0" + bytes.length + "\0");
      hash.update(bytes);
    }
  }
  return hash.digest("hex");
}
