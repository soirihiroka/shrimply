"""Shared helpers for the icon check scripts.

All check scripts report through :class:`Checker` so their output has the same
shape::

    error: icons/foo.svg: <path id="bar"> has transform="translate(1 2)"
    warning: icons/baz.svg: <path/> has a foreground-stroke class but ...

    1 error, 1 warning

Successful runs print ``All checks passed.`` and exit with 0. Failing runs
exit with 1.
"""

from pathlib import Path
import sys


def iter_icons(*directories):
    """Yield SVG files from the given directories, in a stable order."""
    roots = [Path(d) for d in (directories or ("icons", "extras")) if Path(d).exists()]
    for root in roots:
        for icon in sorted(root.iterdir()):
            if icon.suffix == ".svg":
                yield icon


def _plural(count, noun):
    return f"{count} {noun}" if count == 1 else f"{count} {noun}s"


class Checker:
    """Collects results from a check and prints them in a consistent format."""

    def __init__(self):
        self.errors = 0
        self.warnings = 0

    def error(self, icon, message):
        self.errors += 1
        print(f"error: {icon}: {message}")

    def warning(self, icon, message):
        self.warnings += 1
        print(f"warning: {icon}: {message}")

    def report(self):
        """Print the summary and return the process exit code."""
        if self.errors:
            print(f"\n{_plural(self.errors, 'error')}, {_plural(self.warnings, 'warning')}")
            return 1

        if self.warnings:
            print(f"All checks passed with {_plural(self.warnings, 'warning')}.")
        else:
            print("All checks passed.")
        return 0

    def exit(self):
        """Print the summary and exit the script."""
        sys.exit(self.report())


def element_name(elem):
    """Return the local tag name of an element (namespace stripped)."""
    return elem.tag.split("}")[-1]


def element_label(elem):
    """Return a human-readable ``<tag id="...">`` label for an element."""
    tag = element_name(elem)
    elem_id = elem.get("id")
    if elem_id:
        return f'<{tag} id="{elem_id}">'
    return f"<{tag}>"
