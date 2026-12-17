#!/usr/bin/env python3
"""Exit 0 if any path from stdin falls outside a workflow's paths-ignore list."""

from pathlib import Path
import re
import sys


def glob_to_regex(pattern: str) -> re.Pattern[str]:
    parts: list[str] = ["^"]
    i = 0
    n = len(pattern)
    while i < n:
        if pattern[i : i + 3] == "**/":
            parts.append("(?:.*/)?")
            i += 3
        elif pattern[i : i + 2] == "**":
            parts.append(".*")
            i += 2
        elif pattern[i] == "*":
            parts.append("[^/]*")
            i += 1
        elif pattern[i] == "?":
            parts.append("[^/]")
            i += 1
        else:
            parts.append(re.escape(pattern[i]))
            i += 1
    parts.append("$")
    return re.compile("".join(parts))


def load_paths_ignore(workflow: Path) -> list[re.Pattern[str]]:
    patterns: list[re.Pattern[str]] = []
    indent: int | None = None
    for raw in workflow.read_text(encoding="utf-8").splitlines():
        stripped = raw.strip()
        if indent is None:
            if stripped.startswith("paths-ignore:"):
                indent = len(raw) - len(raw.lstrip(" "))
            continue
        if not stripped or stripped.startswith("#"):
            continue
        current = len(raw) - len(raw.lstrip(" "))
        if current <= indent:
            break
        if stripped.startswith("- "):
            value = stripped[2:].strip().strip('"\'')
            patterns.append(glob_to_regex(value))
    return patterns


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: paths-changed.py WORKFLOW < changed-files.txt", file=sys.stderr)
        return 2
    ignored = load_paths_ignore(Path(sys.argv[1]))
    changed = [line.strip() for line in sys.stdin if line.strip()]
    for path in changed:
        if not any(pattern.match(path) for pattern in ignored):
            return 0
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
