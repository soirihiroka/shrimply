ROOT := $(abspath ../../..)
FF := $(ROOT)/external/ffmpeg
OUT := $(ROOT)/target/h264
WEB := $(OUT)/browser-run
CARGO ?= cargo
BUN ?= bun
export CARGO_TARGET_DIR := $(OUT)/rust
FFFLAGS := --disable-everything --disable-autodetect --disable-programs --disable-doc --disable-network --disable-avformat --disable-avdevice --disable-avfilter --disable-swscale --disable-swresample --enable-decoder=h264,hevc,vp8,vp9
WASM := wasm32-unknown-unknown
BINDGEN ?= $(or $(wildcard $(OUT)/wasm-bindgen),wasm-bindgen)

.SECONDARY: $(OUT)/cpu-multi/dav1d/src/libdav1d.a $(OUT)/threaded-fast/dav1d/src/libdav1d.a $(OUT)/cpu-multi/archives $(OUT)/threaded-fast/archives
.PHONY: all native wasm check prepare-wgpu
PYTHON ?= $(if $(filter Windows_NT,$(OS)),python,python3)
prepare-wgpu:
	@$(PYTHON) $(ROOT)/packaging/native_sources.py wgpu
all: native wasm

# Seed versions from the editor lockfile before resolving the standalone subset.
Cargo.lock:
	cp $(ROOT)/Cargo.lock $@

$(OUT)/cpu-multi/config.h:
	mkdir -p $(@D)
	cd $(@D) && $(FF)/configure $(FFFLAGS) --enable-pic

$(OUT)/threaded-fast/config.h:
	mkdir -p $(@D)
	cd $(@D) && $(FF)/configure $(FFFLAGS) --arch=wasm32 --target-os=none --enable-cross-compile --cc=emcc --ar=emar --ranlib=emranlib --nm=emnm --disable-debug --enable-pthreads --disable-runtime-cpudetect --enable-simd128 --extra-cflags="-msimd128 -pthread" --extra-ldflags=-pthread

$(OUT)/%/archives: $(OUT)/%/config.h
	$(MAKE) -C $(@D) libavcodec/libavcodec.a libavutil/libavutil.a
	touch $@

HOOKS := $(addprefix $(FF)/libavcodec/,hevc/filter.c vp8.c vp9lpf.c h264_mb.c libdav1d.c av1_parse.c aom_film_grain.c aom_film_grain_template.c) hooks.py hevc/sao.inc vpx/vp8.inc vpx/vp9.inc
INCLUDES = -I$(@D)/dav1d/include -I$(DAV1D)/include -I$(@D) -I$(FF) -I$(FF)/libavcodec -I$(FF)/libavcodec/hevc
OBJECTS := front.o filter.o vp8.o vp9lpf.o grain.o libdav1d.o av1_parse.o
$(OUT)/threaded-fast/objects: CC := emcc -msimd128 -pthread
$(OUT)/%/objects: front.c av1/grain.c $(OUT)/%/dav1d/src/libdav1d.a h264/reconstruction.inc $(HOOKS) $(OUT)/%/archives
	python3 hooks.py $(FF) $(@D)
	$(CC) -O3 -fPIC $(INCLUDES) -c front.c -o $(@D)/front.o
	cd $(@D) && $(CC) -O3 -fPIC $(INCLUDES) -DHAVE_AV_CONFIG_H -DBUILDING_avcodec -c filter.c vp8.c vp9lpf.c $(CURDIR)/av1/grain.c $(FF)/libavcodec/libdav1d.c $(FF)/libavcodec/av1_parse.c
	touch $@

$(OUT)/cpu-multi/libfront.a: $(OUT)/cpu-multi/objects
	cd $(@D) && ar rcs libfront.a $(OBJECTS)

native: Cargo.lock $(OUT)/cpu-multi/libfront.a | prepare-wgpu
	$(CARGO) build --release

$(WEB)/front.js: $(OUT)/threaded-fast/objects $(OUT)/threaded-fast/simd.o Makefile
	mkdir -p $(WEB)
	emcc -O3 -msimd128 -pthread -sPTHREAD_POOL_SIZE=12 -sINITIAL_MEMORY=536870912 $(addprefix $(OUT)/threaded-fast/,$(OBJECTS) simd.o) $(AV1_SPLIT) $(OUT)/threaded-fast/libavcodec/libavcodec.a $(OUT)/threaded-fast/libavutil/libavutil.a $(OUT)/threaded-fast/dav1d/src/libdav1d.a -sMODULARIZE=1 -sEXPORT_ES6=1 -sALLOW_MEMORY_GROWTH=1 -sEXPORTED_RUNTIME_METHODS=HEAPU8 -sEXPORTED_FUNCTIONS=_malloc,_free -o $@

$(WEB)/webcodecs.js: ../shrimply-video-codec/src/webcodecs.ts
	mkdir -p $(WEB)
	$(BUN) build $< --target browser --format esm --outfile "$@"

wasm: Cargo.lock $(WEB)/front.js $(WEB)/webcodecs.js | prepare-wgpu
	$(CARGO) build --lib --release --target $(WASM)
	$(BINDGEN) --target web --out-dir $(WEB) $(CARGO_TARGET_DIR)/$(WASM)/release/shrimply_decode.wasm

check: Cargo.lock $(OUT)/cpu-multi/libfront.a | prepare-wgpu
	$(CARGO) fmt --all --check
	$(CARGO) clippy --workspace --release --all-targets -- -D warnings
	$(CARGO) clippy --release --lib --target $(WASM) -- -D warnings


.PHONY: fmt
fmt: | prepare-wgpu
	$(CARGO) fmt --all
include av1/dav1d.mk
