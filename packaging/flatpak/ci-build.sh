#!/usr/bin/env bash
set -euo pipefail

mkdir -p "$FLATPAK_BUILD_DIR" "$FLATPAK_STATE_DIR"
flatpak-builder --user --ccache --disable-rofiles-fuse --force-clean \
    --state-dir="$FLATPAK_STATE_DIR" --install-deps-from=flathub \
    "$@" "$FLATPAK_BUILD_DIR" "$FLATPAK_MANIFEST"
