# Optional local builds. No provider is built by the application workspace.
ROOT := $(abspath ../..)
BUILD := $(ROOT)/target/nonfree-codec
WORKER_TARGET_DIR ?= $(BUILD)/cargo
FFMPEG := $(ROOT)/external/ffmpeg
BRAW_HEADERS ?= $(BRAW_SDK)/Include
CARGO ?= cargo
NVCC ?= nvcc

ifeq ($(OS),Windows_NT)
SHELL := bash.exe
CXX := cl.exe
MSVC_HOST := $(if $(filter arm64,$(VSCMD_ARG_HOST_ARCH)),arm64,x64)
MSVC_TARGET := $(if $(filter arm64,$(VSCMD_ARG_TGT_ARCH)),arm64,x64)
MSVC_BIN := $(patsubst %/,%,$(subst \,/,$(VCToolsInstallDir)))/bin/Host$(MSVC_HOST)/$(MSVC_TARGET)
# Git Bash places its own link.exe ahead of the Visual Studio linker.
BUILD_ENV := PATH="$$(cygpath -u "$(MSVC_BIN)"):$$PATH"
WORKER_PLATFORM := $(if $(filter arm64,$(MSVC_TARGET)),aarch64,x86_64)-pc-windows-msvc
WORKER_SUFFIX := .exe
RED_IMPORT := $(if $(filter arm64,$(MSVC_TARGET)),winarm64/R3DSDK-2022MD.lib,win64/R3DSDK-2017MD.lib)
RED_LINK = "$$(cygpath -m "$(RED_SDK)/Lib/$(RED_IMPORT)")"
BRAW_LINK := oleaut32.lib
adapter = $(BUILD_ENV) MSYS2_ARG_CONV_EXCL='*' $(CXX) -nologo -std:c++17 -EHsc -MD -O2 -LD \
	-I"$$(cygpath -m "$(2)")" "$(1).cpp" \
	-Fo"$$(cygpath -m "$(BUILD)/$(1).obj")" -Fe"$$(cygpath -m "$(BUILD)/shrimply-$(1).dll")" $(3)
else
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

.PHONY: all fetch worker red-worker braw-worker braw braw-adapter red red-adapter red-cuda red-cuda-adapter fdk package-braw install-braw-runtime
all: worker

$(BUILD):
	mkdir -p "$@"

fetch:
	$(CARGO) fetch --locked --manifest-path worker/Cargo.toml $(if $(WORKER_PLATFORM),--target $(WORKER_PLATFORM))

worker: red-worker braw-worker

red-worker braw-worker: | $(BUILD)
	+$(BUILD_ENV) $(CARGO) build --locked --release --bin "shrimply-$@" --manifest-path worker/Cargo.toml --target-dir "$(WORKER_TARGET_DIR)" $(if $(WORKER_PLATFORM),--target $(WORKER_PLATFORM))
	cp "$(WORKER_TARGET_DIR)/$(if $(WORKER_PLATFORM),$(WORKER_PLATFORM)/)release/shrimply-$@$(WORKER_SUFFIX)" "$(BUILD)/shrimply-$@$(WORKER_SUFFIX)"

braw: braw-worker braw-adapter

ifeq ($(OS),Windows_NT)
braw-adapter: | $(BUILD)
	set -eu; headers="$(BRAW_HEADERS)"; \
	if [ ! -f "$$headers/BlackmagicRawAPI.h" ]; then \
		test -f "$$headers/BlackmagicRawAPI.idl"; \
		mkdir -p "$(BUILD)/braw-headers"; \
		$(BUILD_ENV) MSYS2_ARG_CONV_EXCL='*' midl.exe /nologo /env x64 \
			/h BlackmagicRawAPI.h \
			/out "$$(cygpath -m "$(BUILD)/braw-headers")" \
			"$$(cygpath -m "$$headers/BlackmagicRawAPI.idl")"; \
		headers="$(BUILD)/braw-headers"; \
	fi; \
	$(call adapter,braw,$$headers,$(BRAW_LINK))
else
braw-adapter: | $(BUILD)
	test -f "$(BRAW_HEADERS)/BlackmagicRawAPI.h"
	$(call adapter,braw,$(BRAW_HEADERS),$(BRAW_LINK))
endif

red: red-worker red-adapter

red-adapter: | $(BUILD)
	test -f "$(RED_SDK)/Include/R3DSDK.h"
	$(call adapter,red,$(RED_SDK)/Include,$(RED_LINK))

red-cuda: red-worker red-cuda-adapter

red-cuda-adapter: | $(BUILD)
	test -f "$(RED_SDK)/Include/R3DSDKCuda.h"
	$(NVCC) -x cu -std=c++17 -O2 -arch=compute_75 -Xcompiler=-fPIC,-pthread -shared \
		-DSHRIMPLY_RED_CUDA -I"$(RED_SDK)/Include" red.cpp \
		-L"$(RED_SDK)/Lib/linux64" -lR3DSDKPIC-cpp11 -ldl -o "$(BUILD)/libshrimply-red-cuda.so"

# Stage only the runtime libraries designated redistributable by the SDK.
package-braw: braw
	set -eu; stage=$$(mktemp -d "$(BUILD)/braw-package.XXXXXXXX"); \
	trap 'rm -rf "$$stage"' EXIT; \
	install -m755 "$(BUILD)/shrimply-braw-worker" "$(BUILD)/libshrimply-braw.so" "$$stage/"; \
	install -m644 LICENSE README.md "$$stage/"; \
	install -m644 "$(BRAW_LICENSE)" "$$stage/Blackmagic-RAW-LICENSE"; \
	$(MAKE) install-braw-runtime BRAW_DEST="$$stage"; \
	trap - EXIT; \
	printf 'Codec package: %s\n' "$$stage"

install-braw-runtime:
	test -n "$(BRAW_DEST)"
	test -f "$(BRAW_REDISTRIBUTABLES)/libBlackmagicRawAPI.so"
	mkdir -p "$(BRAW_DEST)/BlackmagicRawAPI"
	find "$(BRAW_REDISTRIBUTABLES)" -maxdepth 1 \( -name '*.so' -o -name '*.so.*' \) \
		-exec cp -L -t "$(BRAW_DEST)/BlackmagicRawAPI" -- {} +
	test -f "$(BRAW_DEST)/BlackmagicRawAPI/libBlackmagicRawAPI.so"

$(BUILD)/ffmpeg-fdk/config.h: $(FFMPEG)/configure Makefile
	pkg-config --exists fdk-aac
	mkdir -p "$(@D)"
	cd "$(@D)" && "$(FFMPEG)/configure" --prefix="$(BUILD)/fdk" \
		--disable-gpl --disable-nonfree --disable-static --enable-shared \
		--enable-libfdk-aac --disable-autodetect --disable-programs --disable-doc

fdk: $(BUILD)/ffmpeg-fdk/config.h
	$(MAKE) -C "$(BUILD)/ffmpeg-fdk" install
