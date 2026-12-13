ROOT := $(abspath ../../..)
CARGO ?= cargo
CARGO_TARGET_DIR ?= $(ROOT)/target
HOST_OS := $(if $(filter Windows_NT,$(OS)),Windows_NT,$(shell uname -s))

ifeq ($(HOST_OS),Linux)
LINUX_FFMPEG_CACHE := $(abspath $(CARGO_TARGET_DIR)/linux-ffmpeg)
LINUX_FFMPEG_PREFIX = $(or $(SHRIMPLY_FFMPEG_PREFIX),$(LINUX_FFMPEG_CACHE)/install)
FFMPEG_PREFIX = $(or $(realpath $(LINUX_FFMPEG_PREFIX)),$(LINUX_FFMPEG_PREFIX))
PKG_CONFIG ?= /usr/bin/pkg-config
PKG_CONFIG_PATH ?= /usr/lib64/pkgconfig:/usr/lib/pkgconfig:/usr/share/pkgconfig
FFMPEG_ENV = PATH="$(FFMPEG_PREFIX)/bin:$(PATH)" \
	LD_LIBRARY_PATH="$(FFMPEG_PREFIX)/lib:/run/host/usr/local/libclang-deps:$${LD_LIBRARY_PATH}" \
	FFMPEG_DIR="$(FFMPEG_PREFIX)" SHRIMPLY_FFMPEG_PREFIX="$(FFMPEG_PREFIX)" \
	PKG_CONFIG="$(PKG_CONFIG)" \
	PKG_CONFIG_PATH="$(FFMPEG_PREFIX)/lib/pkgconfig:$(PKG_CONFIG_PATH)" \
	LIBRARY_PATH="$(FFMPEG_PREFIX)/lib:$${LIBRARY_PATH}" \
	RUSTFLAGS="-Zpre-link-arg=-L$(FFMPEG_PREFIX)/lib -C link-arg=-fuse-ld=lld"
endif

.PHONY: build check test bench bench-build fmt wasm-check wasm-build

build:
	$(CARGO) build --release -p shrimply-audio

check:
	$(CARGO) fmt -p shrimply-audio -- --check
	$(CARGO) clippy --release -p shrimply-audio --all-targets -- -D warnings

test:
	$(CARGO) test --release -p shrimply-audio

wasm-check:
	RUSTFLAGS="-C target-feature=+simd128" $(CARGO) check --target wasm32-unknown-unknown -p shrimply-audio

wasm-build:
	RUSTFLAGS="-C target-feature=+simd128" $(CARGO) build --release --target wasm32-unknown-unknown -p shrimply-audio

bench-build:
	$(FFMPEG_ENV) $(CARGO) build --release -p shrimply-audio --features ffmpeg-bench --example bench_ffmpeg

bench: bench-build
	$(FFMPEG_ENV) $(CARGO_TARGET_DIR)/release/examples/bench_ffmpeg $(BENCH_ARGS)

fmt:
	$(CARGO) fmt -p shrimply-audio
