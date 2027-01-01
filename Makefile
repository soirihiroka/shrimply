.DEFAULT_GOAL := build

HOST_OS := $(if $(filter Windows_NT,$(OS)),Windows_NT,$(shell uname -s))
PYTHON ?= $(if $(filter Windows_NT,$(HOST_OS)),python,python3)
CARGO ?= cargo
CARGO_TARGET_DIR ?= target
ifeq ($(HOST_OS),Windows_NT)
WINDOWS_DEPS_ROOT ?= $(CURDIR)/target/windows-deps
VCPKG_ROOT ?= $(WINDOWS_DEPS_ROOT)/vcpkg
VCPKG_INSTALLED_DIR ?= $(WINDOWS_DEPS_ROOT)/installed
FFMPEG_DIR := $(VCPKG_INSTALLED_DIR)/x64-windows
endif
DNF ?= sudo dnf
INSTALL ?= install
PKG_CONFIG ?= $(if $(filter Windows_NT,$(HOST_OS)),pkg-config,/usr/bin/pkg-config)
PKG_CONFIG_PATH ?= /usr/lib64/pkgconfig:/usr/lib/pkgconfig:/usr/share/pkgconfig
ifeq ($(HOST_OS),Linux)
LINUX_FFMPEG_CACHE := $(abspath $(CARGO_TARGET_DIR)/linux-ffmpeg)
LINUX_FFMPEG_PREFIX = $(or $(SHRIMPLY_FFMPEG_PREFIX),$(LINUX_FFMPEG_CACHE)/install)
# Use the resolved source-specific prefix so a gitlink update invalidates Rust bindings.
FFMPEG_PREFIX = $(or $(realpath $(LINUX_FFMPEG_PREFIX)),$(LINUX_FFMPEG_PREFIX))
FFMPEG_RUNTIME_ENV = PATH="$(FFMPEG_PREFIX)/bin:$(PATH)" LD_LIBRARY_PATH="$(FFMPEG_PREFIX)/lib$${LD_LIBRARY_PATH:+:$$LD_LIBRARY_PATH}"
HOST_MEDIA_ENV = $(FFMPEG_RUNTIME_ENV) FFMPEG_DIR="$(FFMPEG_PREFIX)" SHRIMPLY_FFMPEG_PREFIX="$(FFMPEG_PREFIX)" \
    PKG_CONFIG_PATH="$(FFMPEG_PREFIX)/lib/pkgconfig:$(PKG_CONFIG_PATH)" LIBRARY_PATH="$(FFMPEG_PREFIX)/lib:$${LIBRARY_PATH}"
else ifeq ($(HOST_OS),Darwin)
# Keep xcrun and native builds on the macOS SDK from the selected developer tools.
export SDKROOT := $(shell xcrun --sdk macosx --show-sdk-path)
FFMPEG_PREFIX = $(MACOS_FFMPEG)/install
FFMPEG_RUNTIME_ENV = PATH="$(FFMPEG_PREFIX)/bin:$(PATH)" FFMPEG_DIR="$(FFMPEG_PREFIX)"
HOST_MEDIA_ENV = $(FFMPEG_RUNTIME_ENV) PKG_CONFIG_PATH="$(MACOS_FFMPEG)/install/lib/pkgconfig:$$PKG_CONFIG_PATH"
else ifeq ($(HOST_OS),Windows_NT)
FFMPEG_PREFIX = $(FFMPEG_DIR)
FFMPEG_RUNTIME_ENV = FFMPEG_DIR="$(FFMPEG_PREFIX)" PATH="$(FFMPEG_PREFIX)/bin:$(PATH)"
HOST_MEDIA_ENV = $(FFMPEG_RUNTIME_ENV) INCLUDE="$(FFMPEG_DIR)/include;$$INCLUDE" LIB="$(FFMPEG_DIR)/lib;$$LIB"
endif
BUILD_ENV = PKG_CONFIG="$(PKG_CONFIG)"
ifeq ($(HOST_OS),Linux)
# Native dependencies can add /usr/lib64 ahead of ffmpeg-sys's link search path.
# Give the project ABI precedence in the final linker command for both profiles.
FFMPEG_LINK_FLAG = -Zpre-link-arg=-L$(FFMPEG_PREFIX)/lib
BUILD_ENV += $(HOST_MEDIA_ENV) RUSTFLAGS="$(FFMPEG_LINK_FLAG) $(or $(RUSTFLAGS),-C link-arg=-fuse-ld=lld)"
else
BUILD_ENV += PKG_CONFIG_PATH="$(PKG_CONFIG_PATH)"
endif
RUST_LIBDIR = $(shell rustc --print target-libdir)
ifeq ($(HOST_OS),Windows_NT)
DEV_RUSTFLAGS ?=
else
DEV_RUSTFLAGS ?= -C prefer-dynamic -C link-arg=-fuse-ld=lld -C link-arg=-Wl,-rpath,$(RUST_LIBDIR)
endif
DEV_BUILD_ENV = $(BUILD_ENV) RUSTFLAGS="$(strip $(FFMPEG_LINK_FLAG) $(DEV_RUSTFLAGS))"

APP_NAME := Shrimply
BIN_NAME := shrimply
NORI_PACKAGE := shrimply-editor
NORI_BIN := shrimply-nori
BINARY_PACKAGES := $(NORI_PACKAGE)
RUST_LOG ?= info,shrimply=debug,shrimply_editor=debug,shrimply_launcher=debug,shrimply_nori=debug
DEV_LOG ?= target/$(BIN_NAME)-dev.log
CRASH_CORE ?= target/$(BIN_NAME).core
CRASH_STACK ?= target/$(BIN_NAME).stack
CRASH_PROFILE ?= debug
CRASH_SINCE ?= -1 day

PREFIX ?= $(HOME)/.local
BINDIR ?= $(PREFIX)/bin
DATADIR ?= $(PREFIX)/share
APPLICATIONSDIR ?= $(DATADIR)/applications
ICONDIR ?= $(DATADIR)/icons/hicolor/scalable/apps
MIMEDIR ?= $(DATADIR)/mime
MIME_ICONDIR ?= $(DATADIR)/icons/hicolor/scalable/mimetypes
LINUX_ASSETS := $(CARGO_TARGET_DIR)/linux-assets
PROJECT_MIME := $(LINUX_ASSETS)/dev.shrimply.Shrimply-mime.xml
PROJECT_ICON := assets/icons/dev.shrimply.Shrimply-project.svg
APP_ID := dev.shrimply.Shrimply
DESKTOP_FILE := $(LINUX_ASSETS)/dev.shrimply.Shrimply.desktop
ifneq ($(PREFIX),/app)
DESKTOP_PATHS = -e 's|^Exec=.*|Exec="$(BINDIR)/$(BIN_NAME)" %f|' -e 's|^TryExec=.*|TryExec=$(BINDIR)/$(BIN_NAME)|'
endif
APP_ICON = $(if $(or $(filter dev,$(SHRIMPLY_RELEASE_CHANNEL)),$(filter %.Dev,$(APP_ID))),assets/icons/dev.shrimply.Shrimply.Dev.svg,assets/icons/dev.shrimply.Shrimply.svg)
MACOS_ICON_SOURCE = $(if $(filter dev,$(SHRIMPLY_RELEASE_CHANNEL)),packaging/macos/dev/Shrimply.icon,packaging/macos/Shrimply.icon)
MACOS_ICON_DIR := $(CARGO_TARGET_DIR)/macos-icon
MACOS_APP := $(CARGO_TARGET_DIR)/debug/Shrimply.app
MACOS_DEPLOYMENT_TARGET ?= 15.0
LIP_SYNC_LICENSE_DIR := $(DATADIR)/licenses/shrimply
ICON_LICENSES := $(wildcard editor/crates/ika-icons/catalogs/*-LICENSE)
MANIM_WORKER_RESOURCE_DIR := $(PREFIX)/share/shrimply/editor/crates/media/visual/manim/manim-bridge/python
MANIM_SOURCE_RESOURCE_DIR := $(PREFIX)/share/shrimply/external/manim

FEDORA_PACKAGES := \
	rust \
	cargo \
	clang \
	clang-devel \
	cmake \
	gcc-c++ \
	gcc15-c++ \
	lld \
	ninja-build \
	openssl-devel \
	pkgconf-pkg-config \
	patchelf \
	nasm \
	nv-codec-headers \
	libva-devel \
	libdrm-devel \
	vulkan-headers \
	spirv-headers-devel \
	gnutls-devel \
	opus-devel \
	lame-devel \
	libvorbis-devel \
	libvpx-devel \
	libdav1d-devel \
	x264-devel \
	x265-devel \
	alsa-lib-devel \
	pipewire-devel \
	libglvnd-devel \
	spirv-tools

ifeq ($(HOST_OS),Linux)
linux-ffmpeg:
ifeq ($(strip $(SHRIMPLY_FFMPEG_PREFIX)),)
	PKG_CONFIG="$(PKG_CONFIG)" PKG_CONFIG_PATH="$(PKG_CONFIG_PATH)" uv run --no-project --python 3.13 python packaging/linux-ffmpeg.py "$(LINUX_FFMPEG_CACHE)"
else
	@test -f "$(FFMPEG_PREFIX)/include/libavcodec/avcodec.h" && test -f "$(FFMPEG_PREFIX)/lib/libavcodec.so" || { echo "Missing packaged FFmpeg under $(FFMPEG_PREFIX)" >&2; exit 1; }
	@$(HOST_MEDIA_ENV) "$(FFMPEG_PREFIX)/bin/ffmpeg" -version | awk -v required="$$(cat external/ffmpeg/RELEASE)" 'NR == 1 { actual = $$3; sub(/^n/, "", actual) } END { if (actual != required || !required) { print "Expected project FFmpeg " required ", found " actual > "/dev/stderr"; exit 1 } }'
endif
native-deps ebi-check ebi-audio: linux-ffmpeg
endif
native-deps:
	@$(PKG_CONFIG) --exists libpipewire-0.3 || { echo "Missing PipeWire development files (pkg-config: libpipewire-0.3)" >&2; exit 1; }

windows-native-deps:
	@test "$(HOST_OS)" = Windows_NT || { echo "Windows targets require native Windows" >&2; exit 1; }
	@command -v cl.exe >/dev/null 2>&1 || { echo "Missing MSVC compiler (cl.exe)" >&2; exit 1; }
	@powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File packaging/windows/verify-ffmpeg.ps1 -FfmpegRoot "$(FFMPEG_DIR)" -DevelopmentFilesOnly

ifeq ($(HOST_OS),Linux)
dev: build
dev: SHELL := /bin/bash
dev:
	@started="$$(date --iso-8601=seconds)"; \
	$(BUILD_ENV) RUST_LOG=$(RUST_LOG) "$(CARGO_TARGET_DIR)/debug/$(NORI_BIN)" 2>&1 \
		| tee >(sed -E 's/\x1B\[[0-9;]*[[:alpha:]]//g' > "$(DEV_LOG)"); \
	status=$${PIPESTATUS[0]}; \
	if [[ $$status -ne 0 ]]; then \
		$(MAKE) crash-report CRASH_SINCE="$$started" CRASH_PROFILE=debug || true; \
		echo "Debug trace: $(DEV_LOG)"; \
	fi; \
	exit $$status
endif

MACOS_FFMPEG := $(abspath $(CARGO_TARGET_DIR)/macos-ffmpeg)
macos-ffmpeg:
	MACOSX_DEPLOYMENT_TARGET=$(MACOS_DEPLOYMENT_TARGET) uv run --no-project --python 3.13 python packaging/macos-ffmpeg.py "$(MACOS_FFMPEG)"

MACOS_BUILD_ENV = $(HOST_MEDIA_ENV) RUSTFLAGS="-C prefer-dynamic -C link-arg=-Wl,-rpath,$(RUST_LIBDIR)" LIBRARY_PATH="$(MACOS_FFMPEG)/install/lib:$$(brew --prefix)/lib" PKG_CONFIG="$$(brew --prefix pkgconf)/bin/pkg-config" CLANG_PATH="$(or $(CLANG_PATH),$$(brew --prefix llvm@22)/bin/clang)" LIBCLANG_PATH="$(or $(LIBCLANG_PATH),$$(brew --prefix llvm@22)/lib)"

macos-icon:
	rm -rf "$(MACOS_ICON_DIR)" && mkdir -p "$(MACOS_ICON_DIR)"
	xcrun actool "$(MACOS_ICON_SOURCE)" --compile "$(MACOS_ICON_DIR)" \
		--app-icon Shrimply --platform macosx --target-device mac \
		--minimum-deployment-target $(MACOS_DEPLOYMENT_TARGET) \
		--output-partial-info-plist "$(MACOS_ICON_DIR)/Info.plist" \
		--output-format human-readable-text --warnings --notices

ifeq ($(HOST_OS),Darwin)
build: macos-ffmpeg macos-icon
	$(MACOS_BUILD_ENV) $(CARGO) build -p $(NORI_PACKAGE) --bins
	MACOSX_DEPLOYMENT_TARGET=$(MACOS_DEPLOYMENT_TARGET) $(MAKE) -C vendor/nonfree-codec worker
	mkdir -p "$(MACOS_APP)/Contents/MacOS" "$(MACOS_APP)/Contents/Resources/licenses"
	cp $(CARGO_TARGET_DIR)/debug/$(NORI_BIN) "$(MACOS_APP)/Contents/MacOS/$(BIN_NAME)"
	cp target/nonfree-codec/shrimply-red-worker target/nonfree-codec/shrimply-braw-worker \
		"$(MACOS_APP)/Contents/MacOS/"
	cp "$(MACOS_FFMPEG)/install/bin/ffmpeg" "$(MACOS_APP)/Contents/MacOS/shrimply-ffmpeg"
	uv run --no-project --python 3.13 python packaging/macos/info-plist.py "$(MACOS_APP)/Contents/Info.plist"
	cp "$(MACOS_ICON_DIR)/Assets.car" "$(MACOS_ICON_DIR)/Shrimply.icns" "$(MACOS_APP)/Contents/Resources/"
	cp vendor/vision/LICENSE "$(MACOS_APP)/Contents/Resources/licenses/OpenCV-Vision.txt"
	cp vendor/rubberband/COPYING "$(MACOS_APP)/Contents/Resources/licenses/Rubber-Band.txt"
	cp vendor/libvpx/LICENSE "$(MACOS_APP)/Contents/Resources/licenses/libvpx.txt"
	cp vendor/libvpx/PATENTS "$(MACOS_APP)/Contents/Resources/licenses/libvpx-PATENTS.txt"
	cp core/crates/panko/src/css/LICENSE "$(MACOS_APP)/Contents/Resources/licenses/GTK-Pango-Color.txt"
	cp core/crates/panko/src/css/NOTICE "$(MACOS_APP)/Contents/Resources/licenses/GTK-Pango-Color-NOTICE.txt"
	cp core/crates/panko/src/perceptual/material-LICENSE "$(MACOS_APP)/Contents/Resources/licenses/Material-Color-Utilities.txt"
	cp core/crates/panko/crates/panko-media/LICENSE-FunDSP "$(MACOS_APP)/Contents/Resources/licenses/FunDSP.txt"
	cp $(ICON_LICENSES) "$(MACOS_APP)/Contents/Resources/licenses/"

dev: dev-mac
dev-mac: build
	$(HOST_MEDIA_ENV) RUST_LOG=$(RUST_LOG) "$(MACOS_APP)/Contents/MacOS/$(BIN_NAME)"
release: macos-release
endif

macos-release: macos-ffmpeg macos-icon
	@test "$$(uname -s)" = Darwin || { echo "macOS release requires macOS" >&2; exit 1; }
	MACOSX_DEPLOYMENT_TARGET=$(MACOS_DEPLOYMENT_TARGET) $(MAKE) -C vendor/nonfree-codec worker
	$(MACOS_BUILD_ENV) RUSTFLAGS="" CARGO_TERM_COLOR=always MACOSX_DEPLOYMENT_TARGET=$(MACOS_DEPLOYMENT_TARGET) $(CARGO) build --release -p $(NORI_PACKAGE) --bins

ifeq ($(HOST_OS),Darwin)
NORI_DEPS := macos-ffmpeg
NORI_ENV = $(MACOS_BUILD_ENV)
else ifeq ($(HOST_OS),Windows_NT)
NORI_DEPS := windows-native-deps
NORI_ENV = $(BUILD_ENV)
else
NORI_DEPS := native-deps
NORI_ENV = $(DEV_BUILD_ENV)
endif

.PHONY: prores-bench
prores-bench: $(NORI_DEPS) | prepare-rust-sources
	$(if $(filter Darwin,$(HOST_OS)),$(MACOS_BUILD_ENV),$(BUILD_ENV)) $(CARGO) run --release --locked -p shrimply-video-codec --example prores -- $(ARGS)

nori-build nori-release: $(NORI_DEPS)
	@$(NORI_ENV) $(CARGO) build --locked -p $(NORI_PACKAGE) $(if $(filter nori-release,$@),--release)

ifeq ($(HOST_OS),Linux)
# Match GNOME Shell's app id without replacing the installed editor or
# registering the build tree as a handler for project documents.
.PHONY: linux-assets nori-dev-entry
linux-assets:
	$(PYTHON) packaging/linux/localize.py "$(LINUX_ASSETS)"

nori-dev-entry: linux-assets
	@dir="$(or $(XDG_DATA_HOME),$(HOME)/.local/share)/applications"; \
	entry="$$dir/$(APP_ID).Devel.desktop"; \
	mkdir -p "$$dir" && sed \
		-e 's|^Name=.*|Name=$(APP_NAME) (Development)|' \
		-e 's|^Exec=.*|Exec=/usr/bin/env "LD_LIBRARY_PATH=$(FFMPEG_PREFIX)/lib" "$(abspath $(CARGO_TARGET_DIR))/debug/$(NORI_BIN)" %f|' \
		-e 's|^TryExec=.*|TryExec=$(abspath $(CARGO_TARGET_DIR))/debug/$(NORI_BIN)|' \
		-e 's|^Icon=.*|Icon=$(abspath $(APP_ICON))|' \
		-e 's|^MimeType=.*|NoDisplay=true|' "$(DESKTOP_FILE)" > "$$entry"
dev-nori: nori-dev-entry
endif

dev-nori: nori-build
	@echo Launching $(APP_NAME)
	@$(HOST_MEDIA_ENV) RUST_LOG="$(RUST_LOG)" "$(CARGO_TARGET_DIR)/debug/$(NORI_BIN)$(if $(filter Windows_NT,$(HOST_OS)),.exe)" $(ARGS)

nori-dev: dev-nori

# make nori-slice ARGS="search adwaita dark focus 232x34 target/search.png"
SLICE ?= slice
.PHONY: nori-slice nori-demo
nori-slice: prepare-rust-sources
	@$(NORI_ENV) $(CARGO) run --locked -p nori-components --example $(SLICE) -- $(ARGS)

# CODE=0 omits the Ebi-backed code editor and its native media dependencies.
ifneq ($(CODE),0)
nori-demo: $(if $(filter Linux,$(HOST_OS)),linux-ffmpeg,$(NORI_DEPS))
nori-demo: DEMO_FEATURES := --features lsp
endif
nori-demo: prepare-rust-sources
	@$(NORI_ENV) $(CARGO) build --locked -p nori-components $(DEMO_FEATURES) --example demo $(ARGS)

-include editor/crates/ebi/web/wasm.mk
NORI_WEB_TARGET := wasm32-unknown-unknown
NORI_WEB_DIR ?= $(CARGO_TARGET_DIR)/nori-web
NORI_WEB_OUT ?= $(NORI_WEB_DIR)/site
WEB_PROFILE ?= release
NORI_BINDGEN_VERSION = $(shell awk '/^name = "wasm-bindgen"$$/{getline; gsub(/"/,"",$$3); print $$3; exit}' Cargo.lock)
WASM_BINDGEN ?= $(or $(wildcard editor/crates/ebi/target/web-tools/$(NORI_BINDGEN_VERSION)/wasm-bindgen),wasm-bindgen)
NORI_WEB_ARGS = --locked -p $(NORI_PACKAGE) --target-dir "$(NORI_WEB_DIR)"

NORI_BROWSER := editor/crates/binaries/editor/web
.PHONY: nori-web nori-web-check nori-browser-check dev-nori-web
nori-browser-check:
	cd $(NORI_BROWSER) && bun install --frozen-lockfile && bun run check

nori-web-check: nori-browser-check | prepare-rust-sources
	$(call wasm_cargo,check $(NORI_WEB_ARGS))

nori-web: | prepare-rust-sources
	$(call wasm_cargo,build $(NORI_WEB_ARGS) --config profile.dev.debug=0 --profile "$(WEB_PROFILE)")
	"$(WASM_BINDGEN)" --target web --remove-name-section --out-dir "$(NORI_WEB_OUT)" "$(NORI_WEB_DIR)/$(NORI_WEB_TARGET)/$(if $(filter dev,$(WEB_PROFILE)),debug,$(WEB_PROFILE))/$(NORI_BIN).wasm"
	$(MAKE) -C editor/crates/ika/crates/ika-video web BUILD="$(abspath $(NORI_WEB_DIR))/decode" OUTPUT="$(abspath $(NORI_WEB_OUT))"
	$(MAKE) -C editor/crates/ika/crates/ika-video web EDITOR_EXPORT=1 BUILD="$(abspath $(NORI_WEB_DIR))/codec" OUTPUT="$(abspath $(NORI_WEB_OUT))"
	cd $(NORI_BROWSER) && bun install --frozen-lockfile && bun run lint && bun run tsc --outDir "$(abspath $(NORI_WEB_OUT))" && bun run tsc -p tsconfig.worker.json --outDir "$(abspath $(NORI_WEB_OUT))"
	cp $(NORI_BROWSER)/index.html editor/crates/ika-icons/catalogs/*-LICENSE "$(NORI_WEB_OUT)/"
	cp "$(APP_ICON)" "$(NORI_WEB_OUT)/shrimply.svg"
	uv run --no-project --python 3.13 python packaging/nori-web-assets.py "$(NORI_WEB_OUT)"

dev-nori-web: nori-web
	uv run --no-project --python 3.13 python -m http.server 8080 --bind 127.0.0.1 --directory "$(NORI_WEB_OUT)"

nori-check: $(NORI_DEPS)
	$(NORI_ENV) $(CARGO) clippy --locked -p $(NORI_PACKAGE) --bins -- -D warnings

.PHONY: face-models
face-models:
	uv run --no-project --python 3.14 python compute-server/scripts/face_models.py

dev-compute-server: face-models
	uv run --project compute-server --locked compute-server/src/main.py

docs:
	bun install --cwd docs --frozen-lockfile
	bun run --cwd docs build

docs-check: docs

ifeq ($(HOST_OS),Linux)
build release: native-deps
	$(if $(filter release,$@),$(BUILD_ENV),$(DEV_BUILD_ENV)) $(CARGO) build $(if $(filter release,$@),--release) -p $(NORI_PACKAGE) --bins

check: fmt-check nori-check ebi-check project-server-check compute-server-check manim-python-check docs-check
else ifeq ($(HOST_OS),Darwin)
check: nori-check fmt-check
else ifeq ($(HOST_OS),Windows_NT)
build: windows-build
dev: windows-dev
release: windows-package
check: windows-check
else
check:
	@echo "make check supports Linux, macOS, and Windows; unsupported platform: $(HOST_OS)" >&2
	@exit 1
endif

ifeq ($(HOST_OS),Windows_NT)
windows-build: nori-build

windows-dev: windows-build
	$(BUILD_ENV) $(HOST_MEDIA_ENV) RUST_LOG="$(RUST_LOG)" $(CARGO_TARGET_DIR)/debug/$(NORI_BIN).exe
else
windows-build windows-dev:
	@echo "$@ requires Windows; current host: $(HOST_OS)" >&2
	@exit 1
endif

windows-check: fmt-check nori-check

ifeq ($(HOST_OS),Windows_NT)
# GNU Make tracks Windows shell mode globally, so choose it once per invocation.
ifneq ($(filter release windows-package,$(MAKECMDGOALS)),)
SHELL := cmd.exe
.SHELLFLAGS := /d /c
else
SHELL := bash.exe
endif
endif

windows-package:
	powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "packaging/windows/windows-release.ps1" -VcpkgRoot "$(VCPKG_ROOT)" -InstalledDir "$(VCPKG_INSTALLED_DIR)" -CargoTargetDir "$(CARGO_TARGET_DIR)" -NoriPackage "$(NORI_PACKAGE)"

	powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File packaging/windows/package.ps1

ebi-audio:
	$(HOST_MEDIA_ENV) $(CARGO) run --release --locked --manifest-path editor/crates/ebi/Cargo.toml -p ebi-cli -- audio $(ARGS)

ebi-check:
	$(HOST_MEDIA_ENV) $(MAKE) -C editor/crates/ebi check CARGO="$(CARGO)"

ifeq ($(HOST_OS),Linux)
ifeq ($(SHRIMPLY_FFMPEG_PREFIX),)
dev-project-server project-server project-server-release project-server-check project-server-test project-server-smoke: linux-ffmpeg
endif
PROJECT_SERVER_ENV = $(HOST_MEDIA_ENV) RUSTFLAGS="$(FFMPEG_LINK_FLAG) -C link-arg=-Wl,-rpath,$(FFMPEG_PREFIX)/lib $(RUSTFLAGS)"
else
PROJECT_SERVER_ENV = $(HOST_MEDIA_ENV)
endif

PROJECT_SERVER_ARGS = --manifest-path project-server/Cargo.toml --locked --target-dir "$(CARGO_TARGET_DIR)"

project-server:
	$(PROJECT_SERVER_ENV) $(CARGO) build $(PROJECT_SERVER_ARGS)

dev-project-server:
	mkdir -p "$(CARGO_TARGET_DIR)"
	$(PROJECT_SERVER_ENV) $(CARGO) run $(PROJECT_SERVER_ARGS) -- 127.0.0.1:27486 "$(CARGO_TARGET_DIR)/project-server-dev.sqlite"

project-server-release:
	$(PROJECT_SERVER_ENV) $(CARGO) build $(PROJECT_SERVER_ARGS) --release

project-server-check:
	$(PROJECT_SERVER_ENV) $(CARGO) clippy $(PROJECT_SERVER_ARGS) --all-targets $(ARGS) -- -D warnings

project-server-test:
	$(PROJECT_SERVER_ENV) $(CARGO) test $(PROJECT_SERVER_ARGS) --workspace --no-fail-fast $(ARGS)

project-server-smoke:
	$(PROJECT_SERVER_ENV) $(CARGO) test $(PROJECT_SERVER_ARGS) --test grpc_smoke $(ARGS)

compute-server-check:
	$(MAKE) -C compute-server check

manim:
	uv run --directory editor/crates/media/visual/manim/manim-bridge/python --python 3.14 python -m shrimply_manim $(ARGS)

manim-python-check:
	uv run --python 3.14 --project editor/crates/media/visual/manim/manim-bridge/python ruff check editor/crates/media/visual/manim/manim-bridge/python/shrimply_manim packaging editor/crates/media/visual/blender/src/worker.py editor/crates/ebi/editors/zed editor/crates/ika-icons/catalogs/import.py
	uv run --python 3.14 --project editor/crates/media/visual/manim/manim-bridge/python pyrefly check --python-version 3.14 --search-path external/manim editor/crates/media/visual/manim/manim-bridge/python/shrimply_manim

fmt fmt-check:
	$(CARGO) fmt $(if $(filter fmt-check,$@),--check)
	$(CARGO) fmt --manifest-path core/Cargo.toml $(if $(filter fmt-check,$@),--check)
	$(CARGO) fmt --manifest-path project-server/Cargo.toml $(if $(filter fmt-check,$@),--check)

lint: nori-check

test: $(NORI_DEPS)
	$(NORI_ENV) $(CARGO) test $(ARGS)

crash-report:
	@pid=""; \
	for _ in $$(seq 1 50); do \
		pid="$$(LC_ALL=C coredumpctl -q --since "$(CRASH_SINCE)" --no-legend list $(BIN_NAME) 2>/dev/null | awk 'END { print $$5 }')"; \
		test -z "$$pid" || break; \
		sleep 0.1; \
	done; \
	test -n "$$pid"; \
	coredumpctl -q -o $(CRASH_CORE) dump "$$pid" >/dev/null 2>&1
	@eu-stack -s -i --core=$(CRASH_CORE) --executable=target/$(CRASH_PROFILE)/$(BIN_NAME) > $(CRASH_STACK) 2>&1 || test $$? -eq 1
	@sed -n '1,80p' $(CRASH_STACK)
	@echo "Full crash stack: $(CRASH_STACK)"
	@echo "Core dump: $(CRASH_CORE)"

clean:
	$(CARGO) clean $(foreach package,$(BINARY_PACKAGES),--package $(package))
deps-fedora:
	$(DNF) install $(FEDORA_PACKAGES)

ifeq ($(HOST_OS),Linux)
.PHONY: flatpak-fetch
flatpak-fetch: | prepare-rust-sources
	$(CARGO) fetch --locked --target "$(WORKER_PLATFORM)"
	$(MAKE) -C vendor/nonfree-codec fetch

install: release linux-assets
	sh packaging/linux/install-manim-worker.sh "$(DESTDIR)$(PREFIX)"
	$(INSTALL) -Dm644 $(APP_ICON) "$(DESTDIR)$(ICONDIR)/$(APP_ID).svg"
	$(INSTALL) -Dm644 $(PROJECT_ICON) "$(DESTDIR)$(MIME_ICONDIR)/$(APP_ID)-project.svg"
	sed 's|dev\.shrimply\.Shrimply-project|$(APP_ID)-project|' "$(PROJECT_MIME)" | $(INSTALL) -Dm644 /dev/stdin "$(DESTDIR)$(MIMEDIR)/packages/$(APP_ID)-mime.xml"
	$(INSTALL) -Dm755 $(CARGO_TARGET_DIR)/release/$(NORI_BIN) "$(DESTDIR)$(BINDIR)/$(BIN_NAME)"
	@test "$$(readlink "$(DESTDIR)$(BINDIR)/ebi" 2>/dev/null)" = "$(BIN_NAME)" || ln -sT "$(BIN_NAME)" "$(DESTDIR)$(BINDIR)/ebi"
ifneq ($(FFMPEG_PREFIX),$(abspath $(DESTDIR)$(PREFIX)))
	$(INSTALL) -m755 "$(FFMPEG_PREFIX)/bin/ffmpeg" "$(DESTDIR)$(BINDIR)/shrimply-ffmpeg"
	sh packaging/linux/install-ffmpeg.sh "$(FFMPEG_PREFIX)" "$(DESTDIR)$(BINDIR)" "$(DESTDIR)$(PREFIX)/lib/shrimply/ffmpeg" shrimply-ffmpeg "$(BIN_NAME)"
endif
	$(INSTALL) -Dm644 vendor/pocketsphinx/LICENSE "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/PocketSphinx-code.txt"
	$(INSTALL) -Dm644 vendor/pocketsphinx/MODEL-LICENSE "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/PocketSphinx-model.txt"
	$(INSTALL) -Dm644 vendor/rhubarb-lip-sync/LICENSE "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/Rhubarb-Lip-Sync.txt"
	$(INSTALL) -Dm644 vendor/vision/LICENSE "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/OpenCV-Vision.txt"
	$(INSTALL) -Dm644 vendor/rubberband/COPYING "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/Rubber-Band.txt"
	$(INSTALL) -Dm644 core/crates/panko/src/css/LICENSE "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/GTK-Pango-Color.txt"
	$(INSTALL) -Dm644 core/crates/panko/src/css/NOTICE "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/GTK-Pango-Color-NOTICE.txt"
	$(INSTALL) -Dm644 core/crates/panko/src/perceptual/material-LICENSE "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/Material-Color-Utilities.txt"
	$(INSTALL) -Dm644 core/crates/panko/crates/panko-media/LICENSE-FunDSP "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/FunDSP.txt"
	$(INSTALL) -m644 $(ICON_LICENSES) "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/"
	sed $(DESKTOP_PATHS) -e 's|^Name=.*|Name=$(APP_NAME)|' -e 's|^Icon=.*|Icon=$(APP_ID)|' "$(DESKTOP_FILE)" | $(INSTALL) -Dm644 /dev/stdin "$(DESTDIR)$(APPLICATIONSDIR)/$(APP_ID).desktop"
	@if test -z "$(DESTDIR)"; then \
		update-mime-database "$(MIMEDIR)"; \
		command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "$(DATADIR)/icons/hicolor" >/dev/null || true; \
		command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$(APPLICATIONSDIR)" >/dev/null || true; \
	fi
	@echo "Installed $(APP_NAME) under $(DESTDIR)$(PREFIX)"

uninstall:
	rm -f "$(DESTDIR)$(BINDIR)/shrimply-ffmpeg"
	@test "$$(readlink "$(DESTDIR)$(BINDIR)/ebi" 2>/dev/null)" != "$(BIN_NAME)" || rm -f "$(DESTDIR)$(BINDIR)/ebi"
	rm -f "$(DESTDIR)$(BINDIR)/$(BIN_NAME)"
	rm -f "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/PocketSphinx-code.txt"
	rm -f "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/PocketSphinx-model.txt"
	rm -f "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/Rhubarb-Lip-Sync.txt"
	rm -f "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/OpenCV-Vision.txt"
	rm -f "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/Rubber-Band.txt"
	rm -f "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/GTK-Pango-Color.txt"
	rm -f "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/GTK-Pango-Color-NOTICE.txt"
	rm -f "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/Material-Color-Utilities.txt"
	rm -f "$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/FunDSP.txt"
	rm -f $(foreach license,$(notdir $(ICON_LICENSES)),"$(DESTDIR)$(LIP_SYNC_LICENSE_DIR)/$(license)")
	rm -f "$(DESTDIR)$(APPLICATIONSDIR)/$(APP_ID).desktop"
	rm -rf "$(DESTDIR)$(MANIM_WORKER_RESOURCE_DIR)" "$(DESTDIR)$(MANIM_SOURCE_RESOURCE_DIR)" "$(DESTDIR)$(PREFIX)/lib/shrimply/ffmpeg"
	rm -f "$(DESTDIR)$(MIMEDIR)/packages/$(APP_ID)-mime.xml" \
		"$(DESTDIR)$(MIME_ICONDIR)/$(APP_ID)-project.svg" "$(DESTDIR)$(ICONDIR)/$(APP_ID).svg"
	@if test -z "$(DESTDIR)"; then \
		if test -d "$(MIMEDIR)"; then update-mime-database "$(MIMEDIR)"; fi; \
		if command -v update-desktop-database >/dev/null 2>&1; then update-desktop-database "$(APPLICATIONSDIR)"; fi; \
		if command -v gtk-update-icon-cache >/dev/null 2>&1; then gtk-update-icon-cache -f -t "$(DATADIR)/icons/hicolor"; fi; \
	fi
endif

# Android's native graph intentionally excludes the desktop editor and media backends.
ANDROID_SDK_ROOT ?= $(HOME)/Android/Sdk
ANDROID_NDK_VERSION ?= 28.2.13676358
ANDROID_NDK_HOME ?= $(ANDROID_SDK_ROOT)/ndk/$(ANDROID_NDK_VERSION)
ANDROID_TOOLCHAIN := $(ANDROID_NDK_HOME)/toolchains/llvm/prebuilt/linux-x86_64
ANDROID_ABI ?= arm64-v8a
ANDROID_TARGET = $(if $(filter arm64-v8a,$(ANDROID_ABI)),aarch64-linux-android,x86_64-linux-android)
ANDROID_CLANG = $(ANDROID_TARGET)33-clang
ANDROID_SERIAL ?=
ANDROID_ADB = adb -s "$(ANDROID_SERIAL)"
ANDROID_PROFILE ?= debug
ANDROID_DEV_SIGN ?= false
ANDROID_GRADLE ?= $(CURDIR)/packaging/android/gradlew
ANDROID_ENV = HOST_CC="$(CC)" HOST_CXX="$(CXX)" ANDROID_HOME="$(ANDROID_SDK_ROOT)" ANDROID_NDK_HOME="$(ANDROID_NDK_HOME)" ANDROID_NDK_ROOT="$(ANDROID_NDK_HOME)" ANDROID_NDK="$(ANDROID_NDK_HOME)" PATH="$(ANDROID_TOOLCHAIN)/bin:$(PATH)" CC="$(ANDROID_TOOLCHAIN)/bin/$(ANDROID_CLANG)" CXX="$(ANDROID_TOOLCHAIN)/bin/$(ANDROID_CLANG)++" AR="$(ANDROID_TOOLCHAIN)/bin/llvm-ar" RUSTFLAGS="-C linker=$(ANDROID_TOOLCHAIN)/bin/$(ANDROID_CLANG) -C link-arg=-Wl,-z,max-page-size=16384"
.PHONY: android-toolchain
android-toolchain:
	@test "$(ANDROID_ABI)" = arm64-v8a -o "$(ANDROID_ABI)" = x86_64 || { echo "Unsupported Android ABI" >&2; exit 1; }
	@test "$(ANDROID_PROFILE)" = debug -o "$(ANDROID_PROFILE)" = release || { echo "Use ANDROID_PROFILE=debug or release" >&2; exit 1; }
	@test "$(ANDROID_PROFILE)" != release -o "$(ANDROID_ABI)" = arm64-v8a || { echo "Android releases require arm64-v8a" >&2; exit 1; }
	rustup target add $(ANDROID_TARGET)

android-deps: android-toolchain
	python3 packaging/android-native.py --ndk "$(ANDROID_NDK_HOME)" --cache "$(CARGO_TARGET_DIR)/android-native" --abi $(ANDROID_ABI) --profile $(ANDROID_PROFILE) --jobs $(or $(CARGO_BUILD_JOBS),4)
	ln -sfn "$(ANDROID_MEDIA_PREFIX)/lib/pkgconfig" "$(ANDROID_MEDIA_PREFIX)/../pkgconfig-$$(cat '$(ANDROID_MEDIA_PREFIX)/../build.sha256')"

# Additional Android demo kernels beyond the workspace dev overrides.
NORI_DEMO_KERNELS := ika ika-fonts fontique ab_glyph_rasterizer
.PHONY: nori-demo-android nori-demo-install
nori-demo-android: android-toolchain prepare-rust-sources
	$(ANDROID_ENV) $(CARGO) build --locked -p nori-components --example nori_demo --target $(ANDROID_TARGET) $(if $(filter release,$(ANDROID_PROFILE)),--release,$(foreach pkg,$(NORI_DEMO_KERNELS),--config profile.dev.package.$(pkg).opt-level=2))
	install -Dm755 $(CARGO_TARGET_DIR)/$(ANDROID_TARGET)/$(ANDROID_PROFILE)/examples/libnori_demo.so packaging/android/nori-demo/build/native/$(ANDROID_ABI)/libnori_demo.so
	ANDROID_HOME="$(ANDROID_SDK_ROOT)" "$(ANDROID_GRADLE)" -p packaging/android -PnativeAbi=$(ANDROID_ABI) :nori-demo:assembleDebug

nori-demo-install: android-device-check nori-demo-android
	$(ANDROID_ADB) install -r packaging/android/nori-demo/build/outputs/apk/debug/nori-demo-debug.apk

android-native: android-deps | prepare-rust-sources
	$(ANDROID_ENV) $(ANDROID_MEDIA_ENV) PKG_CONFIG_ALL_STATIC=1 $(CARGO) build -p shrimply-editor-android --target $(ANDROID_TARGET) $(if $(filter release,$(ANDROID_PROFILE)),--release)
	mkdir -p packaging/android/app/src/main/jniLibs/$(ANDROID_ABI)
	cp $(CARGO_TARGET_DIR)/$(ANDROID_TARGET)/$(ANDROID_PROFILE)/libshrimply_android.so packaging/android/app/src/main/jniLibs/$(ANDROID_ABI)/
	cp "$(ANDROID_TOOLCHAIN)/sysroot/usr/lib/$(ANDROID_TARGET)/libc++_shared.so" packaging/android/app/src/main/jniLibs/$(ANDROID_ABI)/

android-build: android-native
	@test -n "$(ANDROID_GRADLE)" || { echo "Set ANDROID_GRADLE to Gradle 9.8.0's executable" >&2; exit 1; }
	ANDROID_HOME="$(ANDROID_SDK_ROOT)" "$(ANDROID_GRADLE)" -p packaging/android -PnativeAbi=$(ANDROID_ABI) -PdevSigning=$(ANDROID_DEV_SIGN) $(if $(SHRIMPLY_RELEASE_CHANNEL),-PreleaseChannel=$(SHRIMPLY_RELEASE_CHANNEL)) :app:assemble$(if $(filter release,$(ANDROID_PROFILE)),Release,Debug)

android-install: ANDROID_DEV_SIGN = true
android-install: android-device-check android-build
	$(ANDROID_ADB) install -r packaging/android/app/build/outputs/apk/$(ANDROID_PROFILE)/app-$(ANDROID_PROFILE)$(if $(and $(filter release,$(ANDROID_PROFILE)),$(filter-out true,$(ANDROID_DEV_SIGN))),-unsigned).apk

android-check: android-deps android-dependency-check
	$(ANDROID_ENV) $(ANDROID_MEDIA_ENV) PKG_CONFIG_ALL_STATIC=1 $(CARGO) clippy -p shrimply-editor-android -p $(NORI_PACKAGE) --target $(ANDROID_TARGET) $(if $(filter release,$(ANDROID_PROFILE)),--release) --no-deps -- -D warnings
	ANDROID_HOME="$(ANDROID_SDK_ROOT)" "$(ANDROID_GRADLE)" -p packaging/android -PnativeAbi=$(ANDROID_ABI) $(if $(SHRIMPLY_RELEASE_CHANNEL),-PreleaseChannel=$(SHRIMPLY_RELEASE_CHANNEL)) compile$(if $(filter release,$(ANDROID_PROFILE)),Release,Debug)Kotlin lint$(if $(filter release,$(ANDROID_PROFILE)),Release,Debug)

android-dependency-check:
	mkdir -p $(CARGO_TARGET_DIR)
	@$(CARGO) tree -p shrimply-editor-android --target $(ANDROID_TARGET) --prefix none --edges normal > $(CARGO_TARGET_DIR)/android-dependencies.txt
	@if rg '^(gtk4[^ ]*|gdk4[^ ]*|shrimply-editor-gtk) ' $(CARGO_TARGET_DIR)/android-dependencies.txt; then echo "Desktop dependency leaked into Android" >&2; exit 1; fi

android-device-check:
	@test -n "$(ANDROID_SERIAL)" || { echo "Set ANDROID_SERIAL to the intended device (wireless IP:port or USB serial)" >&2; exit 1; }

ANDROID_MEDIA_PREFIX = $(abspath $(CARGO_TARGET_DIR)/android-native/$(ANDROID_ABI)/$(ANDROID_PROFILE)/install)
# ffmpeg-sys bundles static archives inside its rlib. A changed recipe must
# change its watched pkg-config environment, rather than only relink the app.
ANDROID_MEDIA_PKG_CONFIG = $(ANDROID_MEDIA_PREFIX)/../pkgconfig-$(shell cat "$(ANDROID_MEDIA_PREFIX)/../build.sha256" 2>/dev/null)
ANDROID_MEDIA_ENV = SYSTEM_DEPS_LINK=static PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_LIBDIR="$(ANDROID_MEDIA_PKG_CONFIG)" PKG_CONFIG_PATH="$(ANDROID_MEDIA_PKG_CONFIG)" BINDGEN_EXTRA_CLANG_ARGS="--sysroot=$(ANDROID_TOOLCHAIN)/sysroot --target=$(ANDROID_TARGET)33"

.PHONY: build release dev dev-mac install uninstall clean
.PHONY: native-deps linux-ffmpeg deps-fedora crash-report
.PHONY: macos-ffmpeg macos-icon macos-release
.PHONY: windows-native-deps windows-build windows-dev windows-check windows-package
.PHONY: android-deps android-native android-build android-check android-install android-device-check android-dependency-check
.PHONY: check lint test fmt fmt-check docs docs-check dev-compute-server compute-server-check manim manim-python-check
.PHONY: ebi-check ebi-audio dev-project-server project-server project-server-release project-server-check project-server-smoke

.PHONY: nori-build nori-release nori-check dev-nori nori-dev

# The root workspace resolves patched manifests even for metadata and fmt.
.PHONY: prepare-rust-sources
prepare-rust-sources:
	@$(PYTHON) packaging/native_sources.py winit wgpu

build release fmt fmt-check lint test clean macos-release windows-package nori-check nori-build nori-release ebi-check ebi-audio android-check android-dependency-check: | prepare-rust-sources

.PHONY: project-server-verify
VERUS ?= verus
project-server-verify:
	$(VERUS) --crate-type=lib --edition=2021 core/crates/project-protocol/src/lineage.rs
