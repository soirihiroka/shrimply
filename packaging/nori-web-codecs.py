"""Build the editor's single-threaded FFmpeg encoders for Emscripten."""
from pathlib import Path
import os
import shutil
import subprocess
import sys
from native_sources import EXTERNAL, build_ogg, encoder_identity, lame_source

root = Path(sys.argv[1]).resolve()
sources = root / "sources"
sources.mkdir(parents=True, exist_ok=True)
prefix = root / "prefix"
stamp = root / "encoders"
identity = encoder_identity(__file__, "aom").hex()
if stamp.is_file() and stamp.read_text() == identity and (prefix / "lib/libaom.a").is_file():
    sys.exit(0)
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
    src = root / "x265" / "source"
    shutil.copytree(EXTERNAL / "x265" / "source", src, dirs_exist_ok=True)
    # Without Git metadata CMake needs the archive version for x265.pc.
    shutil.copy2(EXTERNAL / "x265" / "x265Version.txt", src.parent)

    def replace(file, old, new):
        path = src / "encoder" / file
        text = path.read_text()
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
build(EXTERNAL / "x264", host, "--enable-static", "--disable-asm", "--disable-cli",
      "--disable-opencl", "--disable-thread", "--bit-depth=8", "--chroma-format=420")
build(synchronous_x265(), "-DEMSCRIPTEN_SYSTEM_PROCESSOR=wasm32", "-DENABLE_ASSEMBLY=OFF", "-DENABLE_SHARED=OFF", "-DENABLE_CLI=OFF",
      "-DENABLE_LIBNUMA=OFF", cmake=True)
build_ogg(prefix, "wasm32-unknown-unknown", "emar", root / "build-ogg", rustflags=("-C", "target-cpu=mvp"))
build(EXTERNAL / "vorbis", f"-DOGG_ROOT={prefix}", "-DVORBIS_LIBS=-lm", cmake=True)
build(EXTERNAL / "opus", "-DOPUS_BUILD_PROGRAMS=OFF", "-DOPUS_BUILD_TESTING=OFF",
      "-DOPUS_DISABLE_INTRINSICS=ON", cmake=True)
build(EXTERNAL / "libvpx", "--target=generic-gnu", "--disable-examples", "--disable-tools",
      "--disable-docs", "--disable-unit-tests", "--disable-multithread", "--disable-runtime-cpu-detect",
      "--disable-vp8-decoder", "--disable-vp9-decoder")
build(EXTERNAL / "aom", "-DAOM_TARGET_CPU=generic", "-DENABLE_DOCS=OFF", "-DENABLE_EXAMPLES=OFF",
      "-DENABLE_TESTS=OFF", "-DENABLE_TOOLS=OFF", "-DCONFIG_MULTITHREAD=0",
      "-DCONFIG_AV1_DECODER=0", "-DCONFIG_AV1_HIGHBITDEPTH=0", cmake=True)
stamp.write_text(identity)
