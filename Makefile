.DEFAULT_GOAL := build

HOST_OS := $(if $(filter Windows_NT,$(OS)),Windows_NT,$(shell uname -s))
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
FFMPEG_RUNTIME_ENV = PATH="$(FFMPEG_PREFIX)/bin:$(PATH)" LD_LIBRARY_PATH="$(FFMPEG_PREFIX)/lib:/run/host/usr/local/libclang-deps:$${LD_LIBRARY_PATH}"
HOST_MEDIA_ENV = $(FFMPEG_RUNTIME_ENV) FFMPEG_DIR="$(FFMPEG_PREFIX)" SHRIMPLY_FFMPEG_PREFIX="$(FFMPEG_PREFIX)" \
    PKG_CONFIG_PATH="$(FFMPEG_PREFIX)/lib/pkgconfig:$(PKG_CONFIG_PATH)" LIBRARY_PATH="$(FFMPEG_PREFIX)/lib:$${LIBRARY_PATH}"
else ifeq ($(HOST_OS),Darwin)
FFMPEG_PREFIX = $(APPKIT_FFMPEG)/install
FFMPEG_RUNTIME_ENV = PATH="$(FFMPEG_PREFIX)/bin:$(PATH)" FFMPEG_DIR="$(FFMPEG_PREFIX)"
HOST_MEDIA_ENV = $(FFMPEG_RUNTIME_ENV) PKG_CONFIG_PATH="$(APPKIT_FFMPEG)/install/lib/pkgconfig:$$PKG_CONFIG_PATH"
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
ifneq ($(HOST_OS),Windows_NT)
BUILD_ENV += LD_LIBRARY_PATH="/run/host/usr/local/libclang-deps:$${LD_LIBRARY_PATH}"
endif
endif
ifneq ($(HOST_OS),Windows_NT)
BUILD_ENV += BINDGEN_EXTRA_CLANG_ARGS="$(if $(wildcard /run/host/usr/lib/llvm-18/lib/clang/18/include),-isystem /run/host/usr/lib/llvm-18/lib/clang/18/include)"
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
EDITOR_PACKAGE := shrimply-editor-gtk
LAUNCHER_PACKAGE := shrimply-launcher-gtk
APPKIT_LAUNCHER_PACKAGE := shrimply-launcher-appkit
APPKIT_EDITOR_PACKAGE := shrimply-editor-appkit
APPKIT_COMPONENT_METAL_PACKAGE := shrimply-framegraph-appkit
FRAMEGRAPH_CORE_PACKAGE := shrimply-framegraph-nori
APPKIT_COMPONENTS_PACKAGE := shrimply-components-appkit
APPKIT_COMPONENTS_DEMO_PACKAGE := shrimply-components-demo-appkit
GTK_COMPONENTS_DEMO_PACKAGE := shrimply-components-demo-gtk
NORI_PACKAGE := shrimply-editor-nori
NORI_BIN := shrimply-nori
BINARY_PACKAGES := \
	$(EDITOR_PACKAGE) \
	$(LAUNCHER_PACKAGE) \
	$(APPKIT_LAUNCHER_PACKAGE) \
	$(APPKIT_EDITOR_PACKAGE) \
	$(APPKIT_COMPONENTS_DEMO_PACKAGE) \
	$(GTK_COMPONENTS_DEMO_PACKAGE) \
	$(NORI_PACKAGE)
RUST_LOG ?= info,shrimply=debug,shrimply_editor=debug,shrimply_launcher=debug,shrimply_nori=debug,shrimply_timeline_gtk=debug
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
PROJECT_MIME := assets/dev.shrimply.Shrimply-mime.xml
PROJECT_ICON := assets/icons/dev.shrimply.Shrimply-project.svg
APP_ID := dev.shrimply.Shrimply
DESKTOP_FILE := assets/$(APP_ID).desktop
ifneq ($(PREFIX),/app)
DESKTOP_PATHS = -e 's|^Exec=.*|Exec="$(BINDIR)/$(BIN_NAME)" %f|' -e 's|^TryExec=.*|TryExec=$(BINDIR)/$(BIN_NAME)|'
endif
APP_ICON := assets/icons/dev.shrimply.Shrimply.svg
APPKIT_ICON_SOURCE := packaging/macos/Shrimply.icon
APPKIT_ICON_DIR := $(CARGO_TARGET_DIR)/macos-icon
APPKIT_APP := $(CARGO_TARGET_DIR)/debug/Shrimply.app
APPKIT_DEPLOYMENT_TARGET ?= 15.0
RSVG_CONVERT ?= rsvg-convert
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
	gobject-introspection-devel \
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
	gtk4-devel \
	libadwaita-devel \
	pipewire-devel \
	libglvnd-devel \
	gtksourceview5-devel \
	vte291-gtk4-devel \
	poppler-glib-devel \
	freetype-devel \
	spirv-tools

ifeq ($(HOST_OS),Linux)
linux-ffmpeg:
ifeq ($(strip $(SHRIMPLY_FFMPEG_PREFIX)),)
	PKG_CONFIG="$(PKG_CONFIG)" PKG_CONFIG_PATH="$(PKG_CONFIG_PATH)" uv run --no-project --python 3.13 python packaging/linux-ffmpeg.py "$(LINUX_FFMPEG_CACHE)"
else
	@test -f "$(FFMPEG_PREFIX)/include/libavcodec/avcodec.h" && test -f "$(FFMPEG_PREFIX)/lib/libavcodec.so" || { echo "Missing packaged FFmpeg under $(FFMPEG_PREFIX)" >&2; exit 1; }
	@$(HOST_MEDIA_ENV) "$(FFMPEG_PREFIX)/bin/ffmpeg" -version | awk -v required="$$(cat external/ffmpeg/RELEASE)" 'NR == 1 { actual = $$3; sub(/^n/, "", actual) } END { if (actual != required || !required) { print "Expected project FFmpeg " required ", found " actual > "/dev/stderr"; exit 1 } }'
endif
native-deps ebi-check: linux-ffmpeg
endif
native-deps:
	@$(PKG_CONFIG) --exists libpipewire-0.3 || { echo "Missing PipeWire development files (pkg-config: libpipewire-0.3)" >&2; exit 1; }
	@$(PKG_CONFIG) --exists poppler-glib || { echo "Missing Poppler GLib development files (pkg-config: poppler-glib)" >&2; exit 1; }

windows-native-deps:
	@test "$(HOST_OS)" = Windows_NT || { echo "Windows targets require native Windows" >&2; exit 1; }
	@command -v cl.exe >/dev/null 2>&1 || { echo "Missing MSVC compiler (cl.exe)" >&2; exit 1; }
	@powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File packaging/windows/verify-ffmpeg.ps1 -FfmpegRoot "$(FFMPEG_DIR)" -DevelopmentFilesOnly
	@$(PKG_CONFIG) --exists poppler-glib pango pangocairo || { echo "Missing vcpkg application libraries" >&2; exit 1; }

ifeq ($(HOST_OS),Linux)
dev: build
dev: SHELL := /bin/bash
dev:
	@started="$$(date --iso-8601=seconds)"; \
	$(BUILD_ENV) RUST_LOG=$(RUST_LOG) "$(CARGO_TARGET_DIR)/debug/$(BIN_NAME)" 2>&1 \
		| tee >(sed -E 's/\x1B\[[0-9;]*[[:alpha:]]//g' > "$(DEV_LOG)"); \
	status=$${PIPESTATUS[0]}; \
	if [[ $$status -ne 0 ]]; then \
		$(MAKE) crash-report CRASH_SINCE="$$started" CRASH_PROFILE=debug || true; \
		echo "Debug trace: $(DEV_LOG)"; \
	fi; \
	exit $$status
endif

APPKIT_FFMPEG := $(abspath $(CARGO_TARGET_DIR)/macos-ffmpeg)
appkit-ffmpeg:
	MACOSX_DEPLOYMENT_TARGET=$(APPKIT_DEPLOYMENT_TARGET) uv run --no-project --python 3.13 python packaging/macos-ffmpeg.py "$(APPKIT_FFMPEG)"

APPKIT_BUILD_ENV = $(HOST_MEDIA_ENV) RUSTFLAGS="-C prefer-dynamic -C link-arg=-Wl,-rpath,$(RUST_LIBDIR)" LIBRARY_PATH="$(APPKIT_FFMPEG)/install/lib:$$(brew --prefix)/lib" PKG_CONFIG="$$(brew --prefix pkgconf)/bin/pkg-config" CLANG_PATH="$$(brew --prefix llvm@22)/bin/clang" LIBCLANG_PATH="$$(brew --prefix llvm@22)/lib"

appkit-icon:
	mkdir -p "$(APPKIT_ICON_DIR)"
	xcrun actool "$(APPKIT_ICON_SOURCE)" --compile "$(APPKIT_ICON_DIR)" \
		--app-icon Shrimply --platform macosx --target-device mac \
		--minimum-deployment-target $(APPKIT_DEPLOYMENT_TARGET) \
		--output-partial-info-plist "$(APPKIT_ICON_DIR)/Info.plist" \
		--output-format human-readable-text --warnings --notices

ifeq ($(HOST_OS),Darwin)
build: appkit-ffmpeg appkit-icon
	$(APPKIT_BUILD_ENV) $(CARGO) build -p $(APPKIT_LAUNCHER_PACKAGE) -p $(APPKIT_EDITOR_PACKAGE) --bins
	MACOSX_DEPLOYMENT_TARGET=$(APPKIT_DEPLOYMENT_TARGET) $(MAKE) -C vendor/nonfree-codec worker
	mkdir -p "$(APPKIT_APP)/Contents/MacOS" "$(APPKIT_APP)/Contents/Resources/licenses"
	cp $(CARGO_TARGET_DIR)/debug/$(BIN_NAME) "$(APPKIT_APP)/Contents/MacOS/$(BIN_NAME)"
	cp target/nonfree-codec/shrimply-red-worker target/nonfree-codec/shrimply-braw-worker \
		"$(APPKIT_APP)/Contents/MacOS/"
	cp "$(APPKIT_FFMPEG)/install/bin/ffmpeg" "$(APPKIT_APP)/Contents/MacOS/shrimply-ffmpeg"
	uv run --no-project --python 3.13 python packaging/macos/info-plist.py "$(APPKIT_APP)/Contents/Info.plist"
	cp "$(APPKIT_ICON_DIR)/Assets.car" "$(APPKIT_ICON_DIR)/Shrimply.icns" "$(APPKIT_APP)/Contents/Resources/"
	cp vendor/vision/LICENSE "$(APPKIT_APP)/Contents/Resources/licenses/OpenCV-Vision.txt"
	cp vendor/rubberband/COPYING "$(APPKIT_APP)/Contents/Resources/licenses/Rubber-Band.txt"
	cp vendor/libvpx/LICENSE "$(APPKIT_APP)/Contents/Resources/licenses/libvpx.txt"
	cp vendor/libvpx/PATENTS "$(APPKIT_APP)/Contents/Resources/licenses/libvpx-PATENTS.txt"
	cp core/crates/panko/src/css/LICENSE "$(APPKIT_APP)/Contents/Resources/licenses/GTK-Pango-Color.txt"
	cp core/crates/panko/src/css/NOTICE "$(APPKIT_APP)/Contents/Resources/licenses/GTK-Pango-Color-NOTICE.txt"
	cp core/crates/panko/src/perceptual/material-LICENSE "$(APPKIT_APP)/Contents/Resources/licenses/Material-Color-Utilities.txt"
	cp core/crates/panko/crates/panko-media/LICENSE-FunDSP "$(APPKIT_APP)/Contents/Resources/licenses/FunDSP.txt"
	cp $(ICON_LICENSES) "$(APPKIT_APP)/Contents/Resources/licenses/"

dev: dev-mac
dev-mac: build
	$(HOST_MEDIA_ENV) RUST_LOG=$(RUST_LOG) "$(APPKIT_APP)/Contents/MacOS/$(BIN_NAME)"
release: appkit-release
endif

appkit-release macos-release: appkit-ffmpeg appkit-icon
	@test "$$(uname -s)" = Darwin || { echo "AppKit release requires macOS" >&2; exit 1; }
	MACOSX_DEPLOYMENT_TARGET=$(APPKIT_DEPLOYMENT_TARGET) $(MAKE) -C vendor/nonfree-codec worker
	$(APPKIT_BUILD_ENV) RUSTFLAGS="" CARGO_TERM_COLOR=always MACOSX_DEPLOYMENT_TARGET=$(APPKIT_DEPLOYMENT_TARGET) $(CARGO) build --release -p $(APPKIT_LAUNCHER_PACKAGE) -p $(APPKIT_EDITOR_PACKAGE) $(if $(filter macos-release,$@),-p $(NORI_PACKAGE)) --bins

appkit-check: appkit-ffmpeg
	@test "$$(uname -s)" = Darwin || { echo "AppKit lint requires macOS" >&2; exit 1; }
	$(APPKIT_BUILD_ENV) $(CARGO) clippy -p $(APPKIT_EDITOR_PACKAGE) -p $(APPKIT_LAUNCHER_PACKAGE) -p $(FRAMEGRAPH_CORE_PACKAGE) -p $(APPKIT_COMPONENT_METAL_PACKAGE) -p $(APPKIT_COMPONENTS_PACKAGE) -p $(APPKIT_COMPONENTS_DEMO_PACKAGE) --all-targets -- -D warnings

appkit-components-showcase: appkit-ffmpeg
	@test "$$(uname -s)" = Darwin || { echo "AppKit components require macOS" >&2; exit 1; }
	$(APPKIT_BUILD_ENV) $(CARGO) run -p $(APPKIT_COMPONENTS_DEMO_PACKAGE)

ifeq ($(HOST_OS),Darwin)
NORI_DEPS := appkit-ffmpeg
NORI_ENV = $(APPKIT_BUILD_ENV)
else ifeq ($(HOST_OS),Windows_NT)
NORI_DEPS := windows-native-deps
NORI_ENV = $(BUILD_ENV)
else
NORI_DEPS := native-deps
NORI_ENV = $(DEV_BUILD_ENV)
endif

nori-build nori-release: $(NORI_DEPS)
	@$(NORI_ENV) $(CARGO) build --locked -p $(NORI_PACKAGE) $(if $(filter nori-release,$@),--release)

ifeq ($(HOST_OS),Linux)
# Match GNOME Shell's app id without replacing the installed editor or
# registering the build tree as a handler for project documents.
.PHONY: nori-dev-entry
nori-dev-entry:
	@dir="$(or $(XDG_DATA_HOME),$(HOME)/.local/share)/applications"; \
	entry="$$dir/dev.shrimply.Shrimply.Nori.Devel.desktop"; \
	mkdir -p "$$dir" && sed \
		-e 's|^Name=.*|Name=Shrimply Nori (Development)|' \
		-e 's|^Exec=.*|Exec=/usr/bin/env "LD_LIBRARY_PATH=$(FFMPEG_PREFIX)/lib" "$(abspath $(CARGO_TARGET_DIR))/debug/$(NORI_BIN)" %f|' \
		-e 's|^TryExec=.*|TryExec=$(abspath $(CARGO_TARGET_DIR))/debug/$(NORI_BIN)|' \
		-e 's|^Icon=.*|Icon=$(abspath $(APP_ICON))|' \
		-e 's|^MimeType=.*|NoDisplay=true|' assets/dev.shrimply.Shrimply.Nori.desktop > "$$entry"
dev-nori: nori-dev-entry
endif

dev-nori: nori-build
	@echo Launching Shrimply Nori
	@$(HOST_MEDIA_ENV) RUST_LOG="$(RUST_LOG)" "$(CARGO_TARGET_DIR)/debug/$(NORI_BIN)$(if $(filter Windows_NT,$(HOST_OS)),.exe)" $(ARGS)

nori-dev: dev-nori

# make nori-slice ARGS="search adwaita dark focus 232x34 target/search.png"
SLICE ?= slice
.PHONY: nori-slice
nori-slice: prepare-winit
	@$(NORI_ENV) $(CARGO) run --locked -p nori-components --example $(SLICE) -- $(ARGS)

include editor/crates/ebi/web/wasm.mk
NORI_WEB_TARGET := wasm32-unknown-unknown
NORI_WEB_DIR ?= $(CARGO_TARGET_DIR)/nori-web
NORI_WEB_OUT ?= $(NORI_WEB_DIR)/site
WEB_PROFILE ?= release
NORI_BINDGEN_VERSION = $(shell awk '/^name = "wasm-bindgen"$$/{getline; gsub(/"/,"",$$3); print $$3; exit}' Cargo.lock)
WASM_BINDGEN ?= $(or $(wildcard editor/crates/ebi/target/web-tools/$(NORI_BINDGEN_VERSION)/wasm-bindgen),wasm-bindgen)
NORI_WEB_ARGS = --locked -p $(NORI_PACKAGE) --target-dir "$(NORI_WEB_DIR)"

.PHONY: nori-web nori-web-check dev-nori-web
nori-web-check: | prepare-winit
	$(call wasm_cargo,check $(NORI_WEB_ARGS))

nori-web: | prepare-winit
	$(call wasm_cargo,build $(NORI_WEB_ARGS) --config profile.dev.debug=0 --profile "$(WEB_PROFILE)")
	"$(WASM_BINDGEN)" --target web --remove-name-section --out-dir "$(NORI_WEB_OUT)" "$(NORI_WEB_DIR)/$(NORI_WEB_TARGET)/$(if $(filter dev,$(WEB_PROFILE)),debug,$(WEB_PROFILE))/$(NORI_BIN).wasm"
	$(MAKE) -C editor/crates/ika/crates/ika-video web WEBM_EXPORT=1 BUILD="$(abspath $(NORI_WEB_DIR))/codec" OUTPUT="$(abspath $(NORI_WEB_OUT))"
	cp editor/crates/binaries/editor-nori/web/index.html docs/source/_static/shrimply.svg editor/crates/ika-icons/catalogs/*-LICENSE "$(NORI_WEB_OUT)/"
	uv run --no-project --python 3.13 python packaging/nori-web-font.py "$(NORI_WEB_OUT)"

dev-nori-web: nori-web
	uv run --no-project --python 3.13 python -m http.server 8080 --bind 127.0.0.1 --directory "$(NORI_WEB_OUT)"

nori-check: $(NORI_DEPS)
	$(NORI_ENV) $(CARGO) clippy --locked -p $(NORI_PACKAGE) --bins -- -D warnings

dev-compute-server:
	uv run --project compute-server --locked compute-server/src/main.py

docs:
	bun install --cwd docs --frozen-lockfile
	bun run --cwd docs build

docs-check: docs

ifeq ($(HOST_OS),Linux)
build release: native-deps
	$(if $(filter release,$@),$(BUILD_ENV),$(DEV_BUILD_ENV)) $(CARGO) build $(if $(filter release,$@),--release) -p $(LAUNCHER_PACKAGE) --bins

check: fmt-check lint nori-check ebi-check project-server-check compute-server-check manim-python-check docs-check
else ifeq ($(HOST_OS),Darwin)
check: appkit-check nori-check fmt-check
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

gtk-components-showcase: native-deps
	$(DEV_BUILD_ENV) $(CARGO) run -p $(GTK_COMPONENTS_DEMO_PACKAGE)

ebi-check:
	$(HOST_MEDIA_ENV) $(MAKE) -C editor/crates/ebi check CARGO="$(CARGO)"

ifeq ($(HOST_OS),Linux)
ifeq ($(SHRIMPLY_FFMPEG_PREFIX),)
dev-project-server project-server project-server-release project-server-check project-server-smoke: linux-ffmpeg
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

project-server-smoke:
	$(PROJECT_SERVER_ENV) $(CARGO) test $(PROJECT_SERVER_ARGS) --test grpc_smoke $(ARGS)

compute-server-check:
	$(MAKE) -C compute-server check

manim:
	uv run --directory editor/crates/media/visual/manim/manim-bridge/python --python 3.14 python -m shrimply_manim $(ARGS)

manim-python-check:
	uv run --python 3.14 --project editor/crates/media/visual/manim/manim-bridge/python pyrefly check --python-version 3.14 --search-path external/manim editor/crates/media/visual/manim/manim-bridge/python/shrimply_manim

fmt fmt-check:
	$(CARGO) fmt $(if $(filter fmt-check,$@),--check)
	$(CARGO) fmt --manifest-path core/Cargo.toml $(if $(filter fmt-check,$@),--check)
	$(CARGO) fmt --manifest-path project-server/Cargo.toml $(if $(filter fmt-check,$@),--check)

lint: native-deps
	$(DEV_BUILD_ENV) $(CARGO) clippy -p $(EDITOR_PACKAGE) -p $(LAUNCHER_PACKAGE) --lib --bins -- -D warnings

test: $(if $(filter Linux,$(HOST_OS)),native-deps)
	$(DEV_BUILD_ENV) $(CARGO) test $(ARGS)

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
flatpak-fetch:
	python3 packaging/winit.py
	$(CARGO) fetch --locked --target "$(WORKER_PLATFORM)"
	$(MAKE) -C vendor/nonfree-codec fetch

install: release
	sh packaging/linux/install-manim-worker.sh "$(DESTDIR)$(PREFIX)"
	$(INSTALL) -Dm644 $(APP_ICON) "$(DESTDIR)$(ICONDIR)/$(APP_ID).svg"
	$(INSTALL) -Dm644 $(PROJECT_ICON) "$(DESTDIR)$(MIME_ICONDIR)/$(APP_ID)-project.svg"
	sed 's|dev\.shrimply\.Shrimply-project|$(APP_ID)-project|' $(PROJECT_MIME) | $(INSTALL) -Dm644 /dev/stdin "$(DESTDIR)$(MIMEDIR)/packages/$(APP_ID)-mime.xml"
	$(INSTALL) -Dm755 $(CARGO_TARGET_DIR)/release/$(BIN_NAME) "$(DESTDIR)$(BINDIR)/$(BIN_NAME)"
	@test "$$(readlink "$(DESTDIR)$(BINDIR)/ebi" 2>/dev/null)" = "$(BIN_NAME)" || ln -sT "$(BIN_NAME)" "$(DESTDIR)$(BINDIR)/ebi"
ifneq ($(FFMPEG_PREFIX),$(abspath $(DESTDIR)$(PREFIX)))
	sh packaging/linux/install-ffmpeg.sh "$(FFMPEG_PREFIX)" "$(DESTDIR)$(BINDIR)" "$(DESTDIR)$(PREFIX)/lib/shrimply/ffmpeg" "$(BIN_NAME)"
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
	sed $(DESKTOP_PATHS) -e 's|^Icon=.*|Icon=$(APP_ID)|' $(DESKTOP_FILE) | $(INSTALL) -Dm644 /dev/stdin "$(DESTDIR)$(APPLICATIONSDIR)/$(APP_ID).desktop"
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
ANDROID_NORI ?= false
ANDROID_GRADLE ?= $(CURDIR)/android/gradlew
ANDROID_ENV = HOST_CC="$(CC)" HOST_CXX="$(CXX)" ANDROID_HOME="$(ANDROID_SDK_ROOT)" ANDROID_NDK_HOME="$(ANDROID_NDK_HOME)" ANDROID_NDK_ROOT="$(ANDROID_NDK_HOME)" ANDROID_NDK="$(ANDROID_NDK_HOME)" PATH="$(ANDROID_TOOLCHAIN)/bin:$(PATH)" CC="$(ANDROID_TOOLCHAIN)/bin/$(ANDROID_CLANG)" CXX="$(ANDROID_TOOLCHAIN)/bin/$(ANDROID_CLANG)++" AR="$(ANDROID_TOOLCHAIN)/bin/llvm-ar" RUSTFLAGS="-C linker=$(ANDROID_TOOLCHAIN)/bin/$(ANDROID_CLANG) -C link-arg=-Wl,-z,max-page-size=16384"
android-deps:
	@test "$(ANDROID_ABI)" = arm64-v8a -o "$(ANDROID_ABI)" = x86_64 || { echo "Unsupported Android ABI" >&2; exit 1; }
	@test "$(ANDROID_PROFILE)" = debug -o "$(ANDROID_PROFILE)" = release || { echo "Use ANDROID_PROFILE=debug or release" >&2; exit 1; }
	@test "$(ANDROID_PROFILE)" != release -o "$(ANDROID_ABI)" = arm64-v8a || { echo "Android releases require arm64-v8a" >&2; exit 1; }
	rustup target add $(ANDROID_TARGET)
	python3 packaging/android-native.py --ndk "$(ANDROID_NDK_HOME)" --cache "$(CARGO_TARGET_DIR)/android-native" --abi $(ANDROID_ABI) --profile $(ANDROID_PROFILE) --jobs $(or $(CARGO_BUILD_JOBS),4)
	ln -sfn "$(ANDROID_MEDIA_PREFIX)/lib/pkgconfig" "$(ANDROID_MEDIA_PREFIX)/../pkgconfig-$$(cat '$(ANDROID_MEDIA_PREFIX)/../build.sha256')"

android-native: android-deps | prepare-winit
	$(ANDROID_ENV) $(ANDROID_MEDIA_ENV) PKG_CONFIG_ALL_STATIC=1 $(CARGO) build -p shrimply-editor-android $(if $(filter true,$(ANDROID_NORI)),--features nori) --target $(ANDROID_TARGET) $(if $(filter release,$(ANDROID_PROFILE)),--release)
	mkdir -p android/app/src/main/jniLibs/$(ANDROID_ABI)
	cp $(CARGO_TARGET_DIR)/$(ANDROID_TARGET)/$(ANDROID_PROFILE)/libshrimply_android.so android/app/src/main/jniLibs/$(ANDROID_ABI)/
	cp "$(ANDROID_TOOLCHAIN)/sysroot/usr/lib/$(ANDROID_TARGET)/libc++_shared.so" android/app/src/main/jniLibs/$(ANDROID_ABI)/

android-build: android-native
	@test -n "$(ANDROID_GRADLE)" || { echo "Set ANDROID_GRADLE to Gradle 9.8.0's executable" >&2; exit 1; }
	ANDROID_HOME="$(ANDROID_SDK_ROOT)" "$(ANDROID_GRADLE)" -p android -PnativeAbi=$(ANDROID_ABI) -PdevSigning=$(ANDROID_DEV_SIGN) -Pnori=$(ANDROID_NORI) assemble$(if $(filter release,$(ANDROID_PROFILE)),Release,Debug)

android-install: ANDROID_DEV_SIGN = true
android-install: android-device-check android-build
	$(ANDROID_ADB) install -r android/app/build/outputs/apk/$(ANDROID_PROFILE)/app-$(ANDROID_PROFILE)$(if $(and $(filter release,$(ANDROID_PROFILE)),$(filter-out true,$(ANDROID_DEV_SIGN))),-unsigned).apk

android-check: android-deps android-dependency-check
	$(ANDROID_ENV) $(ANDROID_MEDIA_ENV) PKG_CONFIG_ALL_STATIC=1 $(CARGO) clippy -p shrimply-editor-android --target $(ANDROID_TARGET) $(if $(filter release,$(ANDROID_PROFILE)),--release) --no-deps -- -D warnings
	ANDROID_HOME="$(ANDROID_SDK_ROOT)" "$(ANDROID_GRADLE)" -p android -PnativeAbi=$(ANDROID_ABI) compile$(if $(filter release,$(ANDROID_PROFILE)),Release,Debug)Kotlin lint$(if $(filter release,$(ANDROID_PROFILE)),Release,Debug)

android-benchmark: android-device-check
	ANDROID_SERIAL="$(ANDROID_SERIAL)" python3 packaging/android-benchmark.py $(or $(STRESS),false)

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
.PHONY: appkit-ffmpeg appkit-icon appkit-release macos-release appkit-check appkit-components-showcase
.PHONY: windows-native-deps windows-build windows-dev windows-check windows-package
.PHONY: android-deps android-native android-build android-check android-install android-device-check android-benchmark android-dependency-check
.PHONY: check lint test fmt fmt-check docs docs-check dev-compute-server compute-server-check manim manim-python-check
.PHONY: gtk-components-showcase ebi-check dev-project-server project-server project-server-release project-server-check project-server-smoke

.PHONY: nori-build nori-release nori-check dev-nori nori-dev

# The root workspace resolves the patched dependency even for metadata and fmt.
.PHONY: prepare-winit
prepare-winit:
	@uv run --no-project --python 3.13 python packaging/winit.py

build release fmt fmt-check lint test clean gtk-components-showcase appkit-check appkit-components-showcase appkit-release macos-release windows-package nori-check nori-build nori-release android-check android-dependency-check: | prepare-winit
