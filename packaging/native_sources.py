"""Verified source snapshots for native dependency builds."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import urllib.request


LAME_VERSION = "3.100"
LAME_SHA256 = "ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e"
REPO = Path(__file__).resolve().parents[1]
EXTERNAL = REPO / "external"
OGG = REPO / "vendor" / "ogg"
FFMPEG = EXTERNAL / "ffmpeg"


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
    repo = EXTERNAL.parent
    setup = f"Run git submodule update --init external/{directory.name}."
    if not directory.is_dir() or not any(directory.iterdir()):
        raise RuntimeError(f"Missing source in {directory}. {setup}")
    if (directory / ".git").exists():
        revision = subprocess.check_output(["git", "-C", directory, "rev-parse", "HEAD"], text=True).strip()
        if (repo / ".git").exists():
            pinned = subprocess.check_output(["git", "-C", repo, "rev-parse", f":external/{directory.name}"], text=True).strip()
            if revision != pinned:
                raise RuntimeError(f"{directory.name} checkout {revision} differs from the project gitlink {pinned}. {setup}")
        return revision
    if (repo / ".git").exists():
        raise RuntimeError(f"{directory.name} submodule is not initialized. {setup}")

    # Exported source archives contain the submodule files without a Git database.
    return directory_digest(directory)


def directory_digest(directory):
    identity = hashlib.sha256()
    for file in sorted(directory.rglob("*")):
        relative = file.relative_to(directory)
        if file.is_file() and "target" not in relative.parts:
            identity.update(relative.as_posix().encode() + b"\0")
            with file.open("rb") as stream:
                identity.update(hashlib.file_digest(stream, "sha256").digest())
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


def ffmpeg_source(cache, *patches):
    import fcntl

    revision = ffmpeg_revision()
    identity = hashlib.sha256(revision.encode())
    for patch in patches:
        identity.update(hashlib.sha256(patch.read_bytes()).digest())
    directory = cache / f"ffmpeg-{identity.hexdigest()}"
    with (cache / ".ffmpeg.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if not directory.is_dir():
            with tempfile.TemporaryDirectory(prefix="ffmpeg-", dir=cache) as staging:
                extracted = Path(staging) / "source"
                if (FFMPEG / ".git").exists():
                    extracted.mkdir()
                    with tempfile.TemporaryFile() as archive:
                        subprocess.run(["git", "-C", FFMPEG, "archive", revision], stdout=archive, check=True)
                        archive.seek(0)
                        with tarfile.open(fileobj=archive) as tar:
                            tar.extractall(extracted, filter="data")
                else:
                    shutil.copytree(FFMPEG, extracted)
                # version.sh otherwise finds the enclosing editor checkout's tag.
                shutil.copyfile(extracted / "RELEASE", extracted / "FF_VERSION")
                for patch in patches:
                    subprocess.run(["patch", "-F", "0", "-s", "-f", "-p1", "-i", str(patch.resolve())],
                                   cwd=extracted, check=True)
                extracted.rename(directory)
    return directory


def lame_source(sources):
    return source(sources, f"lame-{LAME_VERSION}", f"https://deb.debian.org/debian/pool/main/l/lame/lame_{LAME_VERSION}.orig.tar.gz", LAME_SHA256)
