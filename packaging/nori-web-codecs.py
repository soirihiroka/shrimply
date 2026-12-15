"""Build the editor's single-threaded FFmpeg encoders for Emscripten."""
from pathlib import Path
import os
import subprocess
import sys
from native_sources import (source, lame_source, opus_source, ogg_source, vorbis_source,
                            vpx_source, x264_source, x265_source)

root = Path(sys.argv[1]).resolve()
sources = root / "sources"
sources.mkdir(parents=True, exist_ok=True)
prefix = root / "prefix"
jobs = sys.argv[2]
os.environ.update(CC="emcc", CXX="em++", RANLIB="emranlib", AR="emar", NM="emnm",
                  CFLAGS="-O3 -msimd128", CXXFLAGS="-O3 -msimd128",
                  PKG_CONFIG_LIBDIR=str(prefix / "lib/pkgconfig"))


def build(src, *args, cmake=False):
    directory = root / ("build-" + src.name)
    directory.mkdir(exist_ok=True)
    if cmake:
        command = ["emcmake", "cmake", str(src), "-DCMAKE_BUILD_TYPE=Release",
                   f"-DCMAKE_INSTALL_PREFIX={prefix}", "-DCMAKE_POLICY_VERSION_MINIMUM=3.5",
                   "-DCMAKE_FIND_ROOT_PATH=" + str(prefix)]
    else:
        command = [str(src / "configure"), f"--prefix={prefix}"]
    subprocess.run([*command, *args], cwd=directory, check=True)
    subprocess.run(["make", "-j" + jobs, "install"], cwd=directory, check=True)


# x265 normally always starts a worker even for a single frame thread. Run
# initialization and compression inline in our non-pthread wasm module.
def synchronous_x265():
    src = x265_source(sources) / "source"
    def replace(file, old, new):
        path = src / "encoder" / file
        text = path.read_text()
        if new in text:
            return
        if text.count(old) != 1:
            raise RuntimeError("Unexpected x265 source in " + file)
        path.write_text(text.replace(old, new))
    replace("frameencoder.h", "    void threadMain();", "public:\n    void threadMain();")
    replace("encoder.cpp", "m_frameEncoder[i]->start();", "m_frameEncoder[i]->threadMain();")
    replace("frameencoder.cpp", "m_enable.trigger();", "compressFrame(0);\n    m_done.trigger();")
    replace("frameencoder.cpp", "m_done.trigger();     /* signal that thread is initialized */",
            "m_done.trigger();\n    return;")
    # Use x265’s in-process condition variables instead of named POSIX semaphores.
    header = src / "common/threading.h"
    header.write_text(header.read_text().replace("__APPLE__", "__EMSCRIPTEN__"))
    return src


host = "--host=i686-unknown-linux"
build(lame_source(sources), host, "--disable-shared", "--disable-frontend", "--disable-decoder",
      "--disable-analyzer-hooks")
build(x264_source(sources), host, "--enable-static", "--disable-asm", "--disable-cli",
      "--disable-opencl", "--disable-thread", "--bit-depth=8", "--chroma-format=420")
build(synchronous_x265(), "-DEMSCRIPTEN_SYSTEM_PROCESSOR=wasm32", "-DENABLE_ASSEMBLY=OFF", "-DENABLE_SHARED=OFF", "-DENABLE_CLI=OFF",
      "-DENABLE_LIBNUMA=OFF", cmake=True)
build(ogg_source(sources), "-DBUILD_TESTING=OFF", "-DINSTALL_DOCS=OFF", cmake=True)
build(vorbis_source(sources), f"-DOGG_ROOT={prefix}", "-DVORBIS_LIBS=-lm", cmake=True)
build(opus_source(sources), "-DOPUS_BUILD_PROGRAMS=OFF", "-DOPUS_BUILD_TESTING=OFF",
      "-DOPUS_DISABLE_INTRINSICS=ON", cmake=True)
build(vpx_source(sources), "--target=generic-gnu", "--disable-examples", "--disable-tools",
      "--disable-docs", "--disable-unit-tests", "--disable-multithread", "--disable-runtime-cpu-detect",
      "--disable-vp8-decoder", "--disable-vp9-decoder")
aom = source(sources, "aom-3.12.1", "https://deb.debian.org/debian/pool/main/a/aom/aom_3.12.1.orig.tar.gz",
             "40c929a41b2a59c24319a699c358351422829b3ae646de31b18cbabed0191962")
build(aom, "-DAOM_TARGET_CPU=generic", "-DENABLE_DOCS=OFF", "-DENABLE_EXAMPLES=OFF",
      "-DENABLE_TESTS=OFF", "-DENABLE_TOOLS=OFF", "-DCONFIG_MULTITHREAD=0",
      "-DCONFIG_AV1_DECODER=0", "-DCONFIG_AV1_HIGHBITDEPTH=0", cmake=True)
