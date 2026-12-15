"""Verified source snapshots for native dependency builds."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import urllib.request


OPUS_VERSION = "1.6.1"
OPUS_SHA256 = "6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1"
LAME_VERSION = "3.100"
LAME_SHA256 = "ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e"
OGG_VERSION = "1.3.6"
OGG_SHA256 = "5c8253428e181840cd20d41f3ca16557a9cc04bad4a3d04cce84808677fa1061"
VORBIS_VERSION = "1.3.7"
VORBIS_SHA256 = "b33cc4934322bcbf6efcbacf49e3ca01aadbea4114ec9589d1b1e9d20f72954b"
VPX_VERSION = "1.15.2"
VPX_SHA256 = "26fcd3db88045dee380e581862a6ef106f49b74b6396ee95c2993a260b4636aa"
X264_REVISION = "b35605ace3ddf7c1a5d67a2eb553f034aef41d55"
X264_SHA256 = "cd71a7515b0e9a012e1ac9b1f8415bebcaf6fc97d4db32286642ac4c0fbe24f9"
X265_VERSION = "4.3"
X265_SHA256 = "fb157f809b74dabbef5002af99489fcaebb4d0073724beffdaaf2be15cbaf7ac"
FFMPEG = Path(__file__).resolve().parents[1] / "external/ffmpeg"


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


def ffmpeg_revision():
    repo = FFMPEG.parents[1]
    setup = "Run git submodule update --init external/ffmpeg."
    if not (FFMPEG / "configure").is_file():
        raise RuntimeError(f"Missing FFmpeg source in {FFMPEG}. {setup}")
    if (FFMPEG / ".git").exists():
        revision = subprocess.check_output(["git", "-C", FFMPEG, "rev-parse", "HEAD"], text=True).strip()
        if (repo / ".git").exists():
            pinned = subprocess.check_output(["git", "-C", repo, "rev-parse", ":external/ffmpeg"], text=True).strip()
            if revision != pinned:
                raise RuntimeError(f"FFmpeg checkout {revision} differs from the project gitlink {pinned}. {setup}")
        return revision
    if (repo / ".git").exists():
        raise RuntimeError(f"FFmpeg submodule is not initialized. {setup}")

    # Exported source archives contain the submodule files without a Git database.
    identity = hashlib.sha256()
    for file in sorted(FFMPEG.rglob("*")):
        if file.is_file():
            identity.update(file.relative_to(FFMPEG).as_posix().encode() + b"\0")
            with file.open("rb") as stream:
                identity.update(hashlib.file_digest(stream, "sha256").digest())
    return identity.hexdigest()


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


def ogg_source(sources):
    return source(sources, f"libogg-{OGG_VERSION}", f"https://downloads.xiph.org/releases/ogg/libogg-{OGG_VERSION}.tar.xz", OGG_SHA256)


def vorbis_source(sources):
    return source(sources, f"libvorbis-{VORBIS_VERSION}", f"https://downloads.xiph.org/releases/vorbis/libvorbis-{VORBIS_VERSION}.tar.xz", VORBIS_SHA256)


def lame_source(sources):
    return source(sources, f"lame-{LAME_VERSION}", f"https://deb.debian.org/debian/pool/main/l/lame/lame_{LAME_VERSION}.orig.tar.gz", LAME_SHA256)


def opus_source(sources):
    return source(sources, f"opus-{OPUS_VERSION}", f"https://downloads.xiph.org/releases/opus/opus-{OPUS_VERSION}.tar.gz", OPUS_SHA256)


def vpx_source(sources):
    return source(sources, f"libvpx-{VPX_VERSION}", f"https://codeload.github.com/webmproject/libvpx/tar.gz/refs/tags/v{VPX_VERSION}", VPX_SHA256)


def x264_source(sources):
    return source(sources, f"x264-{X264_REVISION}", f"https://code.videolan.org/videolan/x264/-/archive/{X264_REVISION}/x264-{X264_REVISION}.tar.gz", X264_SHA256)


def x265_source(sources):
    return source(sources, f"x265-{X265_VERSION}", f"https://codeload.github.com/Multicorewareinc/x265/tar.gz/refs/tags/{X265_VERSION}", X265_SHA256)
