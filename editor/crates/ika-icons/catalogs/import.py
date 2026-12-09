"""Import the pinned SVG archives listed in README.md."""

import gzip
from pathlib import Path
import re
import sys
import tarfile


def svg_files(archive):
    with tarfile.open(archive, "r:gz") as source:
        for member in source:
            if member.isfile() and member.name.endswith(".svg"):
                yield Path(member.name), source.extractfile(member).read().decode().strip()


def fluent(archive):
    chosen = {}
    for path, svg in svg_files(archive):
        if str(path.parent) != "package/icons":
            continue
        match = re.fullmatch(r"(.+)_(\d+)_(regular|filled|light)", path.stem)
        if match is None or "<clipPath" in svg:
            continue
        name, size, style = match.groups()
        size = int(size)
        rank = (abs(size - 24), -size)
        key = (style, name)
        if key not in chosen or rank < chosen[key][0]:
            chosen[key] = (rank, svg)
    return {key: svg for key, (_, svg) in chosen.items()}


def material(archive):
    icons = {}
    for path, svg in svg_files(archive):
        style = path.parent.name
        if style not in ("outlined", "rounded", "sharp"):
            continue
        name = path.stem
        if name.endswith("-fill"):
            name = name.removesuffix("-fill")
            style += "-filled"
        icons[style, name] = svg
    return icons


if __name__ == "__main__":
    directory = Path(__file__).parent
    for name, icons in (("fluent", fluent(sys.argv[1])), ("material", material(sys.argv[2]))):
        assert icons and all("\t" not in svg and "\n" not in svg for svg in icons.values())
        rows = "".join(sorted(f"{icon}\t{style}\t{svg}\n" for (style, icon), svg in icons.items()))
        (directory / f"{name}.tsv.gz").write_bytes(gzip.compress(rows.encode(), mtime=0))
        print(f"{name}: {len(icons)} icons")
