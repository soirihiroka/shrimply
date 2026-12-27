"""Prepare pinned sources before Cargo resolves manifests or native builds start."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import urllib.request


LAME_VERSION = "3.100"
LAME_SHA256 = "ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e"
REPO = Path(__file__).resolve().parents[1]
EXTERNAL = REPO / "external"
OGG = REPO / "vendor" / "ogg"
FFMPEG = EXTERNAL / "ffmpeg"
PATCH = REPO / "patch"
RUST_PATCHES = {
    "winit": PATCH / "winit/platform.patch",
    "wgpu": PATCH / "wgpu/vulkan.patch",
}
FFMPEG_PATCHES = PATCH / "ffmpeg"
NVENC_ALPHA = FFMPEG_PATCHES / "nvenc-alpha.patch"
MACOS_HARDWARE = FFMPEG_PATCHES / "macos/hardware.patch"
ANDROID_PATCHES = tuple(FFMPEG_PATCHES / "android" / f"{name}.patch"
                        for name in ("hardware", "encoder", "qp", "capture"))
WINDOWS_PATCHES = (
    FFMPEG_PATCHES / "windows/prebuilt-bin2c.patch",
    FFMPEG_PATCHES / "windows/libmp3lame-msvc.patch",
    NVENC_ALPHA,
)


def source(cache, name, url, digest):
    import fcntl

    archive = cache / url.rsplit("/", 1)[1]
    directory = cache / name
    with (cache / f".{name}.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if not archive.exists():
            with tempfile.TemporaryDirectory(dir=cache) as staging:
                temporary = Path(staging) / archive.name
                with urllib.request.urlopen(url, timeout=60) as response, temporary.open("wb") as output:
                    shutil.copyfileobj(response, output)
                verify_archive(temporary, digest)
                temporary.replace(archive)
        else:
            verify_archive(archive, digest)
        if not directory.is_dir():
            with tempfile.TemporaryDirectory(prefix="extract-", dir=cache) as staging:
                with tarfile.open(archive) as compressed:
                    compressed.extractall(staging, filter="data")
                (Path(staging) / name).rename(directory)
    return directory


def verify_archive(archive, digest):
    with archive.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
            raise RuntimeError(f"checksum mismatch for {archive.name}")


def external_revision(directory):
    setup = f"Run git submodule update --init external/{directory.name}."
    if not directory.is_dir() or not any(directory.iterdir()):
        raise RuntimeError(f"Missing source in {directory}. {setup}")
    if (directory / ".git").exists():
        revision = subprocess.check_output(["git", "-C", directory, "rev-parse", "HEAD"], text=True).strip()
        if (REPO / ".git").exists():
            pinned = subprocess.check_output(["git", "-C", REPO, "rev-parse", f":external/{directory.name}"], text=True).strip()
            if revision != pinned:
                raise RuntimeError(f"{directory.name} checkout {revision} differs from the project gitlink {pinned}. {setup}")
        return revision
    if (REPO / ".git").exists():
        raise RuntimeError(f"{directory.name} submodule is not initialized. {setup}")

    # Exported source archives contain the submodule files without a Git database.
    return directory_digest(directory)


def directory_digest(directory):
    identity = hashlib.sha256()
    for file in sorted(directory.rglob("*")):
        relative = file.relative_to(directory)
        if file.is_file() and "target" not in relative.parts:
            identity.update(relative.as_posix().encode() + b"\0")
            identity.update(hashlib.sha256(file.read_bytes()).digest())
    return identity.hexdigest()


def ffmpeg_revision():
    return external_revision(FFMPEG)


def encoder_identity(script, *extra):
    digest = hashlib.sha256(Path(script).read_bytes() + Path(__file__).read_bytes())
    digest.update(directory_digest(OGG).encode())
    for name in ("vorbis", "opus", "libvpx", "x264", "x265", *extra):
        digest.update(external_revision(EXTERNAL / name).encode())
    return digest.digest()


def build_ogg(prefix, target, archiver, workdir, *, rustflags=(), opt_level="3", debuginfo=False):
    import tomllib

    prefix, workdir = Path(prefix), Path(workdir)
    workdir.mkdir(parents=True, exist_ok=True)
    lib_dir = prefix / "lib"
    inc_dir = prefix / "include/ogg"
    pc_dir = lib_dir / "pkgconfig"
    lib_dir.mkdir(parents=True, exist_ok=True)
    inc_dir.mkdir(parents=True, exist_ok=True)
    pc_dir.mkdir(parents=True, exist_ok=True)

    obj = workdir / "ogg.o"
    archive = lib_dir / "libogg.a"
    command = [
        "rustc", "--edition=2024", "--crate-name=ogg", "--crate-type=lib", "--emit=obj",
        "-C", "codegen-units=1", "-C", f"opt-level={opt_level}",
        "-C", "panic=abort", "-C", "overflow-checks=off", "-C", "debug-assertions=off",
        *(["-C", "debuginfo=2"] if debuginfo else []),
        "--target", target, *rustflags,
        str(OGG / "src/lib.rs"), "-o", str(obj),
    ]
    subprocess.run(command, check=True)
    archive.unlink(missing_ok=True)
    subprocess.run([archiver, "rcs", str(archive), str(obj)], check=True)

    for header in ("ogg.h", "os_types.h"):
        shutil.copy2(OGG / "include/ogg" / header, inc_dir / header)
    version = tomllib.loads((OGG / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    (pc_dir / "ogg.pc").write_text(
        f"prefix={prefix}\n"
        "exec_prefix=${prefix}\n"
        "libdir=${prefix}/lib\n"
        "includedir=${prefix}/include\n\n"
        "Name: ogg\n"
        "Description: ogg is a library for manipulating ogg bitstreams\n"
        f"Version: {version}\n"
        "Requires:\n"
        "Conflicts:\n"
        "Libs: -L${libdir} -logg\n"
        "Cflags: -I${includedir}\n",
        encoding="utf-8",
    )


def patch_identity(revision, patches):
    identity = hashlib.sha256(revision.encode())
    for patch in patches:
        identity.update(hashlib.sha256(patch.read_bytes()).digest())
    return identity.hexdigest()


def prepare_tree(source, revision, patches, destination, stamp=None):
    with tempfile.TemporaryDirectory(prefix=f"{source.name}-", dir=destination.parent) as staging:
        tree = Path(staging) / "source"
        # Older system Python on macOS lacks tar extraction filters.
        if (source / ".git").exists() and hasattr(tarfile, "data_filter"):
            tree.mkdir()
            with tempfile.TemporaryFile() as archive:
                subprocess.run(["git", "-C", source, "archive", revision], stdout=archive, check=True)
                archive.seek(0)
                with tarfile.open(fileobj=archive) as tar:
                    tar.extractall(tree, filter="data")
        else:
            shutil.copytree(source, tree, ignore=shutil.ignore_patterns(".git", "target"))
        if source == FFMPEG:
            # version.sh otherwise finds the enclosing editor checkout's tag.
            shutil.copyfile(tree / "RELEASE", tree / "FF_VERSION")
        for patch in patches:
            if source != FFMPEG and shutil.which("git"):
                subprocess.run(["git", "-C", REPO, "apply", "--directory", tree.relative_to(REPO).as_posix(),
                                patch], check=True)
            else:
                subprocess.run(["patch", "-F", "0", "-s", "-f", "-p1", "-i", patch], cwd=tree, check=True)
        if stamp is not None:
            (tree / ".patched").write_text(stamp)
            if destination.exists():
                shutil.rmtree(destination)
        tree.rename(destination)


def ffmpeg_source(cache, *patches):
    import fcntl

    revision = ffmpeg_revision()
    directory = cache / f"ffmpeg-{patch_identity(revision, patches)}"
    with (cache / ".ffmpeg.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if not directory.is_dir():
            prepare_tree(FFMPEG, revision, patches, directory)
    return directory


def prepare_rust_source(name):
    source = EXTERNAL / name
    if not (source / "Cargo.toml").is_file():
        subprocess.run(["git", "-C", REPO, "submodule", "update", "--init", f"external/{name}"], check=True)
    revision = external_revision(source)
    patches = (RUST_PATCHES[name],)
    version = patch_identity(revision, patches)
    destination = REPO / "target" / name
    stamp = destination / ".patched"
    if not stamp.is_file() or stamp.read_text() != version:
        destination.parent.mkdir(exist_ok=True)
        prepare_tree(source, revision, patches, destination, version)


def lame_source(sources):
    return source(sources, f"lame-{LAME_VERSION}", f"https://deb.debian.org/debian/pool/main/l/lame/lame_{LAME_VERSION}.orig.tar.gz", LAME_SHA256)


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("crates", nargs="+", choices=RUST_PATCHES)
    for name in parser.parse_args().crates:
        prepare_rust_source(name)
