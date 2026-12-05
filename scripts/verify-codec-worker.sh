#!/usr/bin/env bash
set -euo pipefail
cat > "$RUNNER_TEMP/codec-provider.c" <<'PROVIDER'
#include "video_v1.h"
#include <stdlib.h>
#include <string.h>
int shrimply_video_open_v1(const char *path, void **clip, struct shrimply_video_info_v1 *info) {
    (void)path;
    *clip = malloc(1);
    *info = (struct shrimply_video_info_v1){2, 2, 24000, 1001, 3};
    return *clip ? 0 : -1;
}
int shrimply_video_read_v1(void *clip, uint64_t index, uint8_t *output, size_t capacity) {
    (void)clip;
    if (capacity != 24 || (uintptr_t)output % 64 != 0) return -1;
    memset(output, (int)index, capacity);
    return 0;
}
void shrimply_video_close_v1(void *clip) { free(clip); }
PROVIDER
if [[ "$RUNNER_OS" == Windows ]]; then
    export PATH="$(cygpath -u "$VCToolsInstallDir")/bin/Hostx64/x64:$PATH"
fi
make -C vendor/nonfree-codec worker
case "$RUNNER_OS" in
    Windows)
        mkdir -p target/nonfree-codec/fixture
        MSYS2_ARG_CONV_EXCL="*" cl.exe -nologo -std:c11 -LD -I"$(cygpath -m "$PWD/vendor/nonfree-codec")" \
            "$(cygpath -m "$RUNNER_TEMP/codec-provider.c")" -Fo"$(cygpath -m "$PWD/target/nonfree-codec/fixture/provider.obj")" \
            -Fe"$(cygpath -m "$PWD/target/nonfree-codec/shrimply-braw.dll")"
        export WORKER_PATH="$(cygpath -m "$PWD/target/nonfree-codec/shrimply-codec-worker.exe")"
        ;;
    macOS)
        cc -dynamiclib -I vendor/nonfree-codec "$RUNNER_TEMP/codec-provider.c" -o target/nonfree-codec/libshrimply-braw.dylib
        export WORKER_PATH="$PWD/target/nonfree-codec/shrimply-codec-worker"
        ;;
    Linux)
        cc -shared -fPIC -I vendor/nonfree-codec "$RUNNER_TEMP/codec-provider.c" -o target/nonfree-codec/libshrimply-braw.so
        export WORKER_PATH="$PWD/target/nonfree-codec/shrimply-codec-worker"
        ;;
esac
make -f - smoke <<'MAKE'
smoke:
	cargo run --locked --release --manifest-path vendor/nonfree-codec/worker/Cargo.toml --target-dir target/nonfree-codec/fixture-target --example ipc-smoke -- "$$WORKER_PATH"
MAKE
