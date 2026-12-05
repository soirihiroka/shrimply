# Optional local builds. No provider is built by the application workspace.
ROOT := $(abspath ../..)
BUILD := $(ROOT)/target/nonfree-codec
FFMPEG := $(ROOT)/external/ffmpeg
BRAW_HEADERS ?= $(BRAW_SDK)/Include
CARGO ?= cargo
NVCC ?= nvcc

ifeq ($(OS),Windows_NT)
CXX := cl.exe
MSVC_HOST := $(if $(filter arm64,$(VSCMD_ARG_HOST_ARCH)),arm64,x64)
MSVC_TARGET := $(if $(filter arm64,$(VSCMD_ARG_TGT_ARCH)),arm64,x64)
MSVC_BIN := $(patsubst %/,%,$(subst \,/,$(VCToolsInstallDir)))/bin/Host$(MSVC_HOST)/$(MSVC_TARGET)
# Git Bash places its own link.exe ahead of the Visual Studio linker.
BUILD_ENV := PATH="$$(cygpath -u "$(MSVC_BIN)"):$$PATH"
WORKER_PLATFORM := $(if $(filter arm64,$(MSVC_TARGET)),aarch64,x86_64)-pc-windows-msvc
WORKER_EXE := shrimply-codec-worker.exe
RED_IMPORT := $(if $(filter arm64,$(VSCMD_ARG_TGT_ARCH)),winarm64/R3DSDK-2022MD.lib,win64/R3DSDK-2017MD.lib)
RED_LINK = "$$(cygpath -m "$(RED_SDK)/Lib/$(RED_IMPORT)")"
BRAW_LINK := oleaut32.lib
adapter = $(BUILD_ENV) MSYS2_ARG_CONV_EXCL='*' $(CXX) -nologo -std:c++17 -EHsc -MD -O2 -LD \
	-I"$$(cygpath -m "$(2)")" "$(1).cpp" \
	-Fo"$$(cygpath -m "$(BUILD)/$(1).obj")" -Fe"$$(cygpath -m "$(BUILD)/shrimply-$(1).dll")" $(3)
else
WORKER_EXE := shrimply-codec-worker
ifeq ($(shell uname -s),Darwin)
SHARED := -dynamiclib
SUFFIX := dylib
RED_LINK := "$(RED_SDK)/Lib/mac64/libR3DSDK-libcpp.a"
BRAW_LINK := -framework CoreFoundation
else
SHARED := -shared
SUFFIX := so
RED_LINK := -L"$(RED_SDK)/Lib/linux64" -lR3DSDKPIC-cpp11 -ldl
BRAW_LINK := -ldl
endif
adapter = $(CXX) -std=c++17 -O2 -fPIC $(SHARED) -I"$(2)" "$(1).cpp" \
	-pthread $(3) -o "$(BUILD)/libshrimply-$(1).$(SUFFIX)"
endif

.PHONY: all worker braw red red-cuda fdk package-braw
all: worker

$(BUILD):
	mkdir -p "$@"

worker: | $(BUILD)
	+$(BUILD_ENV) $(CARGO) build --locked --release --manifest-path worker/Cargo.toml --target-dir "$(BUILD)/cargo" $(if $(WORKER_PLATFORM),--target $(WORKER_PLATFORM))
	install -m755 "$(BUILD)/cargo/$(if $(WORKER_PLATFORM),$(WORKER_PLATFORM)/)release/$(WORKER_EXE)" "$(BUILD)/$(WORKER_EXE)"

braw: worker
	test -f "$(BRAW_HEADERS)/BlackmagicRawAPI.h"
	$(call adapter,braw,$(BRAW_HEADERS),$(BRAW_LINK))

red: worker
	test -f "$(RED_SDK)/Include/R3DSDK.h"
	$(call adapter,red,$(RED_SDK)/Include,$(RED_LINK))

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
