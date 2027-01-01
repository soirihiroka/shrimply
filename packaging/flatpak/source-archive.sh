#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 1 ]]; then
    echo "usage: source-archive.sh OUTPUT.tar" >&2
    exit 2
fi

# The Git index is the source manifest, including initialized submodules.
# Docker ignore patterns have different tar semantics: 'cache' also excludes
# legitimate Rust modules such as ebi-lang/src/cache/parsed.rs.
source_root="$(git rev-parse --show-toplevel)"
source_time="$(git -C "$source_root" show -s --format=%ct HEAD)"
# flatpak-fetch prepares the patched crates while the Git metadata is available.
{
    git -C "$source_root" ls-files --recurse-submodules -z
    find target/winit target/wgpu -print0
} \
    | tar -C "$source_root" --group=0 --no-recursion --null \
        --numeric-owner --owner=0 --mtime="@$source_time" -cf "$1" -T -
