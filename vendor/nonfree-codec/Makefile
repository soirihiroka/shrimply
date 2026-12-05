# This package has no dependency on the Shrimply or Ebi executables.
ROOT := $(abspath ../..)
BUILD := $(abspath $(ROOT)/target/nonfree-codec)
BIN := $(BUILD)/bin
FFMPEG := $(ROOT)/external/ffmpeg
RUSTC ?= rustc

.PHONY: all fdk braw package-braw
all: $(BIN)/shrimply-codecs

$(BIN):
	mkdir -p "$@"

$(BIN)/shrimply-codecs: codecs.rs | $(BIN)
	+$(RUSTC) --edition=2024 -O "$<" -o "$@"

$(BUILD)/fdk/config.h: $(FFMPEG)/configure Makefile
	pkg-config --exists fdk-aac
	mkdir -p "$(@D)"
	cd "$(@D)" && "$(FFMPEG)/configure" --disable-gpl --disable-nonfree \
		--enable-libfdk-aac --disable-autodetect --disable-ffplay --disable-ffprobe \
		--disable-doc --disable-debug --disable-network --disable-everything \
		--enable-protocol=file,pipe --enable-demuxer=aac,aiff,flac,matroska,mov,mp3,ogg,wav \
		--enable-muxer=adts,ipod,wav --enable-parser=aac,flac,mpegaudio,opus,vorbis \
		--enable-decoder='aac,alac,flac,libfdk_aac,mp3,opus,pcm_*,vorbis' \
		--enable-encoder=libfdk_aac,pcm_s16le,pcm_f32le --enable-filter=aresample,aformat,anull,atrim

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
