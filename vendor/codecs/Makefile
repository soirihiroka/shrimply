# This package has no dependency on the Shrimply or Ebi executables.
ROOT := $(abspath ../..)
BUILD := $(abspath $(ROOT)/target/vendor-codecs)
BIN := $(BUILD)/bin
FFMPEG := $(ROOT)/external/ffmpeg
RUSTC ?= rustc

.PHONY: all aac fdk braw package-braw
all: aac

$(BIN):
	mkdir -p "$@"

$(BIN)/shrimply-codecs: codecs.rs | $(BIN)
	$(RUSTC) --edition=2024 -O "$<" -o "$@"

aac: $(BIN)/shrimply-codecs
	$(CARGO) build --locked --release --manifest-path shrimply-aac/Cargo.toml --bin shrimply-aac --target-dir "$(BUILD)/cargo"
	install -m755 "$(BUILD)/cargo/release/shrimply-aac" "$(BIN)/shrimply-aac"

CARGO ?= cargo

$(BUILD)/fdk/config.h: $(FFMPEG)/configure Makefile
	pkg-config --exists fdk-aac
	mkdir -p "$(@D)"
	cd "$(@D)" && "$(FFMPEG)/configure" --disable-gpl --disable-nonfree \
		--enable-libfdk-aac --disable-autodetect --disable-ffplay --disable-ffprobe \
		--disable-doc --disable-debug --disable-network

fdk: $(BIN)/shrimply-codecs $(BUILD)/fdk/config.h
	$(MAKE) -C "$(BUILD)/fdk" ffmpeg
	install -m755 "$(BUILD)/fdk/ffmpeg" "$(BIN)/shrimply-ffmpeg-fdk"

# BRAW_SDK is the extracted Linux SDK directory containing Include/.
braw: $(BIN)/shrimply-codecs
	test -f "$(BRAW_SDK)/Include/BlackmagicRawAPI.h"
	$(CXX) -std=c++17 -O2 -I"$(BRAW_SDK)/Include" braw.cpp \
		"$(BRAW_SDK)/Include/BlackmagicRawAPIDispatch.cpp" -pthread -ldl -o "$(BIN)/shrimply-braw"

# Supply the SDK-designated redistributable files and their accompanying license.
package-braw: braw
	test -f "$(BRAW_REDISTRIBUTABLES)/libBlackmagicRawAPI.so"
	test -f "$(BRAW_LICENSE)"
	set -eu; stage=$$(mktemp -d "$(BUILD)/braw-package.XXXXXXXX"); \
	trap 'rm -rf "$$stage"' EXIT; \
	mkdir "$$stage/BlackmagicRawAPI"; \
	install -m755 "$(BIN)/shrimply-codecs" "$(BIN)/shrimply-braw" "$$stage/"; \
	install -m644 LICENSE README.md "$$stage/"; \
	install -m644 "$(BRAW_LICENSE)" "$$stage/Blackmagic-RAW-LICENSE"; \
	find "$(BRAW_REDISTRIBUTABLES)" -maxdepth 1 \( -name '*.so' -o -name '*.so.*' \) \
		-exec cp -L -t "$$stage/BlackmagicRawAPI" -- {} +; \
	test -f "$$stage/BlackmagicRawAPI/libBlackmagicRawAPI.so"; \
	trap - EXIT; \
	printf 'Codec package: %s\n' "$$stage"
