# Optional local builds. No provider is built by the application workspace.
ROOT := $(abspath ../..)
BUILD := $(ROOT)/target/nonfree-codec
FFMPEG := $(ROOT)/external/ffmpeg

.PHONY: all worker braw red red-cuda fdk package-braw
all: worker

$(BUILD):
	mkdir -p "$@"

worker: | $(BUILD)
	+$(CARGO) build --locked --release --manifest-path worker/Cargo.toml --target-dir "$(BUILD)/cargo"
	install -m755 "$(BUILD)/cargo/release/shrimply-codec-worker" "$(BUILD)/shrimply-codec-worker"

CARGO ?= cargo
NVCC ?= nvcc

# BRAW_SDK is the extracted Linux SDK directory containing Include/.
braw: worker
	test -f "$(BRAW_SDK)/Include/BlackmagicRawAPI.h"
	$(CXX) -std=c++17 -O2 -fPIC -shared -I"$(BRAW_SDK)/Include" braw.cpp \
		"$(BRAW_SDK)/Include/BlackmagicRawAPIDispatch.cpp" -pthread -ldl -o "$(BUILD)/libshrimply-braw.so"

red: worker
	test -f "$(RED_SDK)/Include/R3DSDK.h"
	$(CXX) -std=c++17 -O2 -fPIC -shared -I"$(RED_SDK)/Include" red.cpp \
		-L"$(RED_SDK)/Lib/linux64" -lR3DSDKPIC-cpp11 -pthread -ldl -o "$(BUILD)/libshrimply-red.so"

red-cuda: worker
	test -f "$(RED_SDK)/Include/R3DSDKCuda.h"
	$(NVCC) -x cu -std=c++17 -O2 -arch=compute_75 -Xcompiler=-fPIC,-pthread -shared \
		-DSHRIMPLY_RED_CUDA -I"$(RED_SDK)/Include" red.cpp \
		-L"$(RED_SDK)/Lib/linux64" -lR3DSDKPIC-cpp11 -ldl -o "$(BUILD)/libshrimply-red-cuda.so"

# Stage only the runtime libraries designated redistributable by the SDK.
package-braw: braw
	test -f "$(BRAW_REDISTRIBUTABLES)/libBlackmagicRawAPI.so"
	test -f "$(BRAW_LICENSE)"
	set -eu; stage=$$(mktemp -d "$(BUILD)/braw-package.XXXXXXXX"); \
	trap 'rm -rf "$$stage"' EXIT; \
	mkdir "$$stage/BlackmagicRawAPI"; \
	install -m755 "$(BUILD)/shrimply-codec-worker" "$(BUILD)/libshrimply-braw.so" "$$stage/"; \
	install -m644 LICENSE README.md "$$stage/"; \
	install -m644 "$(BRAW_LICENSE)" "$$stage/Blackmagic-RAW-LICENSE"; \
	find "$(BRAW_REDISTRIBUTABLES)" -maxdepth 1 \( -name '*.so' -o -name '*.so.*' \) \
		-exec cp -L -t "$$stage/BlackmagicRawAPI" -- {} +; \
	test -f "$$stage/BlackmagicRawAPI/libBlackmagicRawAPI.so"; \
	trap - EXIT; \
	printf 'Codec package: %s\n' "$$stage"

$(BUILD)/ffmpeg-fdk/config.h: $(FFMPEG)/configure Makefile
	pkg-config --exists fdk-aac
	mkdir -p "$(@D)"
	cd "$(@D)" && "$(FFMPEG)/configure" --prefix="$(BUILD)/fdk" \
		--disable-gpl --disable-nonfree --disable-static --enable-shared \
		--enable-libfdk-aac --disable-autodetect --disable-programs --disable-doc

fdk: $(BUILD)/ffmpeg-fdk/config.h
	$(MAKE) -C "$(BUILD)/ffmpeg-fdk" install
