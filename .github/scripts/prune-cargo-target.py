#!/usr/bin/env python3
"""Prune stale Cargo build-dir units so CI target caches stay bounded across commits."""

from __future__ import annotations

import argparse
import json
import re
import shutil
from collections import defaultdict
from pathlib import Path

HEX_RE = re.compile(r"^[0-9a-f]{16}$")


def dir_size(path: Path) -> int:
    total = 0
    for item in path.rglob("*"):
        try:
            if item.is_file() and not item.is_symlink():
                total += item.stat().st_size
        except OSError:
            pass
    return total


def unit_bucket_and_mtime(unit_dir: Path) -> tuple[tuple | None, float]:
    """Identify a Cargo unit's exact build variant from fingerprint metadata.

    Units sharing the same (stem, rustc, path, target, profile, compile_kind,
    features, rustflags) are older/newer rebuilds of the exact same unit, while
    different crate versions, targets, feature sets, or clippy/test modes get
    distinct buckets so live units are never evicted.
    """
    fp_dir = unit_dir / "fingerprint"
    if not fp_dir.is_dir():
        return None, 0.0
    ts_files = [e for e in fp_dir.iterdir() if e.name.endswith(".timestamp")]
    if not ts_files:
        return None, 0.0
    newest = 0.0
    for entry in ts_files:
        try:
            mtime = entry.stat().st_mtime
            if mtime > newest:
                newest = mtime
        except OSError:
            pass
    stems = sorted(e.name[: -len(".timestamp")] for e in ts_files)
    meta: list[tuple] = []
    for stem in stems:
        jf = fp_dir / f"{stem}.json"
        if jf.is_file():
            try:
                data = json.loads(jf.read_text())
            except (OSError, json.JSONDecodeError):
                return None, 0.0
            meta.append(
                (
                    stem,
                    data.get("rustc"),
                    data.get("path"),
                    data.get("target"),
                    data.get("profile"),
                    data.get("compile_kind"),
                    tuple(data.get("features") or ()),
                    tuple(data.get("rustflags") or ()),
                )
            )
        else:
            meta.append((stem,))
    return tuple(meta), newest


def prune_profile_dir(profile_dir: Path, dry_run: bool) -> tuple[int, int]:
    removed_dirs = 0
    removed_bytes = 0
    if not profile_dir.is_dir():
        return 0, 0

    # CI runs with CARGO_INCREMENTAL=0; any leftover incremental dir is dead weight.
    inc = profile_dir / "incremental"
    if inc.is_dir():
        removed_bytes += dir_size(inc)
        removed_dirs += 1
        if not dry_run:
            shutil.rmtree(inc, ignore_errors=True)

    build_dir = profile_dir / "build"
    if not build_dir.is_dir():
        return removed_dirs, removed_bytes

    for crate_dir in sorted(build_dir.iterdir()):
        if not crate_dir.is_dir():
            continue
        groups: dict[tuple, list[tuple[float, Path]]] = defaultdict(list)
        stale: list[Path] = []
        for child in crate_dir.iterdir():
            if not (child.is_dir() and HEX_RE.match(child.name)):
                continue
            bucket, mtime = unit_bucket_and_mtime(child)
            if bucket is None:
                stale.append(child)
            else:
                groups[bucket].append((mtime, child))
        for units in groups.values():
            if len(units) <= 1:
                continue
            units.sort(key=lambda item: item[0], reverse=True)
            stale.extend(path for _, path in units[1:])
        for path in stale:
            removed_bytes += dir_size(path)
            removed_dirs += 1
            if not dry_run:
                shutil.rmtree(path, ignore_errors=True)

    return removed_dirs, removed_bytes


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "dirs", nargs="+", type=Path, help="Cargo profile directories to prune"
    )
    parser.add_argument(
        "--dry-run", action="store_true", help="Report what would be pruned"
    )
    args = parser.parse_args()

    total_dirs = 0
    total_bytes = 0
    for target in args.dirs:
        d, b = prune_profile_dir(target, args.dry_run)
        total_dirs += d
        total_bytes += b
    verb = "Would prune" if args.dry_run else "Pruned"
    print(
        f"{verb} {total_dirs} stale Cargo build dirs ({total_bytes / (1024 * 1024):.1f} MiB)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
