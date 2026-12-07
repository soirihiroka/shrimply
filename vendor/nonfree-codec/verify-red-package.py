#!/usr/bin/env python3
"""Open and decode a public R3D sample using the packaged adapter and SDK."""

import ctypes as ffi
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
from urllib.request import urlopen
import uuid
from zipfile import ZipFile


class VideoInfo(ffi.Structure):
    _fields_ = [
        ("width", ffi.c_uint32),
        ("height", ffi.c_uint32),
        ("rate_num", ffi.c_uint32),
        ("rate_den", ffi.c_uint32),
        ("frames", ffi.c_uint64),
    ]


def decode(adapter, source):
    dll = ffi.CDLL(str(adapter))
    open_clip = dll.shrimply_video_open_v1
    open_clip.argtypes = [ffi.c_char_p, ffi.POINTER(ffi.c_void_p), ffi.POINTER(VideoInfo)]
    read = dll.shrimply_video_read_v1
    read.argtypes = [ffi.c_void_p, ffi.c_uint64, ffi.c_void_p, ffi.c_size_t]
    close = dll.shrimply_video_close_v1
    close.argtypes = [ffi.c_void_p]
    close.restype = None

    handle = ffi.c_void_p()
    info = VideoInfo()
    status = open_clip(str(source).encode("utf-8"), ffi.byref(handle), ffi.byref(info))
    if status != 0 or not handle:
        raise RuntimeError(f"Could not open the RED sample ({status})")
    try:
        assert (info.width, info.height, info.frames) == (4096, 2304, 10)
        size = info.width * info.height * 6
        storage = ffi.create_string_buffer(size + 63)
        address = (ffi.addressof(storage) + 63) & ~63
        for frame in (0, info.frames - 1):
            status = read(handle, frame, address, size)
            if status != 0:
                raise RuntimeError(f"Could not decode RED frame {frame} ({status})")
            assert any(ffi.string_at(address, size)), "Expected nonzero RGB48 pixels"
    finally:
        close(handle)
    return (info.width, info.height, info.rate_num, info.rate_den, info.frames)


def verify(output, package, worker_directory):
    adapter_name, worker_name = {
        "r3d-macos-arm64": ("libshrimply-red.dylib", "shrimply-red-worker"),
        "r3d-windows-x86_64": ("shrimply-red.dll", "shrimply-red-worker.exe"),
    }[package]
    offer = json.loads((output / f"{package}.json").read_text(encoding="utf-8"))
    archive = output / f"{package}-{offer['sha256']}.zip"
    assert archive.stat().st_size == offer["size"]
    with archive.open("rb") as data:
        assert hashlib.file_digest(data, "sha256").hexdigest() == offer["sha256"]

    with tempfile.TemporaryDirectory(prefix="red-codec-") as scratch:
        root = Path(scratch)
        directory = root / "shrimply" / "codecs" / "r3d"
        with ZipFile(archive) as bundle:
            assert bundle.read("END-USER-LICENSE.txt").decode("utf-8") == offer["agreement"]
            bundle.extractall(directory)
        (directory / "enabled").touch()
        source = root / "ColorDots.R3D"
        with urlopen(
            "https://samples.ffmpeg.org/r3d/build%2312_4k-ColorDots-T8-1-21-1.R3D",
            timeout=60,
        ) as response:
            sample = response.read(16 * 1024 * 1024 + 1)
        assert hashlib.sha256(sample).hexdigest() == (
            "afb436feb6afc13617a1cce2c9dc42153fb962bd3c20e79c8c4aed432e7cd104"
        )
        source.write_bytes(sample)

        env = dict(
            os.environ,
            XDG_DATA_HOME=scratch,
            SHRIMPLY_CODEC_PACKAGES="",
            R3DSDK_DIR=str(directory / "RED"),
        )
        env.pop("SHRIMPLY_RED_PREVIEW", None)
        # The child unloads the adapter before Windows removes the temporary DLLs.
        decoded = subprocess.run(
            [sys.executable, __file__, "decode", directory / adapter_name, source],
            stdout=subprocess.PIPE,
            env=env,
            timeout=60,
            check=True,
        )
        info = tuple(json.loads(decoded.stdout))
        worker = subprocess.run(
            [worker_directory / worker_name, f"red-test-{uuid.uuid4()}", "r3d", source],
            input=b"",
            stdout=subprocess.PIPE,
            env=env,
            timeout=60,
            check=True,
        )
        assert struct.unpack("<IIIIQ", worker.stdout) == info
        print(f"{package}: opened the R3D in the IPC worker and decoded frames 0 and {info[-1] - 1}")


if __name__ == "__main__":
    output, package, worker = sys.argv[1:]
    if output == "decode":
        print(json.dumps(decode(Path(package), Path(worker))))
    else:
        verify(Path(output).resolve(), package, Path(worker).resolve())
